//! The pictures as they are handed over, in files: `<name>-left.ppm`, `-right.ppm`, `-panelN.ppm` (half the size
//! each way, which is enough to look at) and `<name>.txt` with where each one is.

use std::mem::ManuallyDrop;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::Interface as _;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};

use crate::{folder, lock, say, Part};

static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn ask(name: String) {
    lock(&NAMES).push(name);
}

pub fn wanted() -> bool {
    !lock(&NAMES).is_empty()
}

/// Copies the pictures now, in the queue they were drawn in, and writes them on another thread. The frame waits
/// for the copy (some milliseconds): no shots while speed is measured.
pub unsafe fn take(device: &ID3D12Device, queue: &ID3D12CommandQueue, parts: Vec<Part>) {
    let Some(name) = lock(&NAMES).pop() else {
        return;
    };
    let Some(dir) = folder() else {
        return;
    };
    let about: Vec<String> = parts
        .iter()
        .map(|p| format!("{}: {} ({:?})\n", p.name, p.about, p.rect))
        .collect();
    let pictures = match copy(device, queue, &parts) {
        Ok(p) => p,
        Err(e) => return say(&format!("COMPLAINT: shot {name}: {e}")),
    };
    let base = dir.join(&name);
    let _ = std::thread::Builder::new()
        .name("practice_xr shot".into())
        .spawn(move || {
            let file = |end: &str| {
                let mut f = base.clone().into_os_string();
                f.push(end);
                f
            };
            for (part, size, bytes) in &pictures {
                let end = format!("-{part}.ppm");
                if let Err(e) = std::fs::write(file(&end), ppm(*size, bytes)) {
                    say(&format!("COMPLAINT: shot {name}{end}: {e}"));
                }
            }
            // (Last: who waits for the shot waits for this file.)
            let _ = std::fs::write(file(".txt"), about.concat());
            say(&format!("shot {name}: {} pictures", pictures.len()));
        });
}

type Picture = (String, [usize; 2], Vec<u8>);

/// Each part's name, its size and its bytes: red, green, blue.
unsafe fn copy(
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    parts: &[Part],
) -> Result<Vec<Picture>, String> {
    let says = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
    let allocator: ID3D12CommandAllocator = device
        .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
        .map_err(says("allocator"))?;
    let list: ID3D12GraphicsCommandList = device
        .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
        .map_err(says("list"))?;
    let mut buffers = Vec::new();
    for part in parts {
        let (buffer, fp) = readback(device, &part.texture.GetDesc()).map_err(says("buffer"))?;
        let (drawn, read) = (
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        list.ResourceBarrier(&[transition(&part.texture, drawn, read)]);
        // SAFETY: copies of the pointers without references of their own, never dropped; the locations do not
        // outlive the resources.
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(std::mem::transmute_copy(&buffer)),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: fp,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(std::mem::transmute_copy(&part.texture)),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        list.ResourceBarrier(&[transition(&part.texture, read, drawn)]);
        buffers.push((buffer, fp));
    }
    list.Close().map_err(says("list"))?;
    let fence: ID3D12Fence = device
        .CreateFence(0, D3D12_FENCE_FLAG_NONE)
        .map_err(says("fence"))?;
    let run: ID3D12CommandList = list.cast().map_err(says("list"))?;
    queue.ExecuteCommandLists(&[Some(run)]);
    queue.Signal(&fence, 1).map_err(says("signal"))?;
    let since = Instant::now();
    while fence.GetCompletedValue() < 1 {
        if since.elapsed() > Duration::from_secs(2) {
            // The card may still be at them: they are never let go.
            std::mem::forget((allocator, list, buffers, fence));
            return Err("the card did not copy it in 2 s".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut out = Vec::new();
    for (part, (buffer, fp)) in parts.iter().zip(&buffers) {
        let mut at = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut at)).map_err(says("map"))?;
        let all = std::slice::from_raw_parts(
            at.cast::<u8>().add(fp.Offset as usize),
            fp.Footprint.RowPitch as usize * (fp.Footprint.Height as usize - 1)
                + fp.Footprint.Width as usize * 4,
        );
        let (size, bytes) = half(
            all,
            fp.Footprint.RowPitch as usize,
            part.rect.map(|v| v.max(0) as usize),
            part.blue_first,
        );
        buffer.Unmap(0, None);
        out.push((part.name.clone(), size, bytes));
    }
    Ok(out)
}

unsafe fn readback(
    device: &ID3D12Device,
    desc: &D3D12_RESOURCE_DESC,
) -> windows::core::Result<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut total = 0u64;
    device.GetCopyableFootprints(desc, 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let buffer = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Alignment: 0,
        Width: total,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let mut made: Option<ID3D12Resource> = None;
    device.CreateCommittedResource(
        &heap,
        D3D12_HEAP_FLAG_NONE,
        &buffer,
        D3D12_RESOURCE_STATE_COPY_DEST,
        None,
        &mut made,
    )?;
    let made = made.ok_or_else(windows::core::Error::empty)?;
    Ok((made, fp))
}

fn transition(
    texture: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a copy of the pointer without a reference of its own, never dropped.
                pResource: unsafe { ManuallyDrop::new(std::mem::transmute_copy(texture)) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

/// The part `[left, top, width, height]` of a picture of four bytes a point, at half its size: red, green, blue,
/// each the mean of four points. (Of the stored values, not of the light: for looking at only.)
fn half(all: &[u8], pitch: usize, rect: [usize; 4], blue_first: bool) -> ([usize; 2], Vec<u8>) {
    let [left, top, width, height] = rect;
    let (w, h) = (width / 2, height / 2);
    let order = if blue_first { [2, 1, 0] } else { [0, 1, 2] };
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let first = (top + 2 * y) * pitch + left * 4;
        let rows = [&all[first..], &all[first + pitch..]];
        for x in 0..w {
            for c in order {
                let at = x * 8 + c;
                let sum: u32 = rows
                    .iter()
                    .map(|r| u32::from(r[at]) + u32::from(r[at + 4]))
                    .sum();
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    ([w, h], out)
}

fn ppm(size: [usize; 2], bytes: &[u8]) -> Vec<u8> {
    let mut out = format!("P6\n{} {}\n255\n", size[0], size[1]).into_bytes();
    out.extend_from_slice(bytes);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_at_half_its_size() {
        // 4 x 4 points, a row of 20 bytes (4 of them unused); blue = x, green = y, red = 100.
        let mut all = vec![0u8; 20 * 4];
        for y in 0..4 {
            for x in 0..4 {
                all[y * 20 + x * 4..][..4].copy_from_slice(&[x as u8 * 10, y as u8 * 10, 100, 255]);
            }
        }
        let (size, out) = half(&all, 20, [2, 0, 2, 4], true);
        assert_eq!(size, [1, 2]);
        assert_eq!(out, [100, 5, 25, 100, 25, 25]);
        assert_eq!(ppm(size, &out).len(), b"P6\n1 2\n255\n".len() + 6);
    }
}
