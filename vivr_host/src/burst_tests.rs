use super::*;
use crate::render::tests::{one_software_card, run, tex_desc, upload};
use windows::core::w;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::LoadLibraryW;

#[test]
fn a_burst_goes_into_a_folder_of_its_own() {
    let beside = Path::new("mods");
    let at = |text| folder(text, beside, "21:04:59.123");
    assert_eq!(at(""), Path::new("mods").join("burst-210459"));
    assert_eq!(at(" \r\n"), Path::new("mods").join("burst-210459"));
    let named = Path::new("X:\\dumps").join("burst-210459");
    // (As Windows PowerShell and Notepad write a file.)
    assert_eq!(at("\u{feff}X:\\dumps\r\n"), named);
    assert_eq!(at("\"X:\\dumps\""), named);
}

#[test]
fn nothing_is_taken_without_room_for_it() {
    let gb = 1u64 << 30;
    let burst = 600 << 20;
    assert_eq!(refused(burst, 8 * gb, 100 * gb), None);
    let memory = refused(burst, 3 * gb + burst - 1, 100 * gb).unwrap();
    assert!(memory.starts_with("too little memory"), "{memory}");
    let disk = refused(burst, 8 * gb, 2 * gb).unwrap();
    assert!(disk.starts_with("too little room on the disk"), "{disk}");
    // What could not be asked counts as none.
    assert!(refused(burst, 0, 0).is_some() && refused(u64::MAX, gb, gb).is_some());
    assert!(free_memory() > 0 && free_disk(&std::env::temp_dir()) > 0);
}

const HEAD: Pose = Pose {
    q: [0.0, 0.6, 0.0, 0.8],
    p: [1.0, 2.0, 3.0],
};

/// On the software card: pictures go in one after the other, each into its own memory, and come out as
/// files with the notes of each. The one of another size in between is left out.
#[test]
fn pictures_in_a_row_are_written_each_with_its_own() {
    let _one = one_software_card();
    let out = std::env::temp_dir().join(format!("vivr_burst_{}", std::process::id()));
    let (w, h, dw, dh) = (70u32, 30u32, 35u32, 15u32);
    // SAFETY: Direct3D 12 calls on objects made here.
    unsafe {
        LoadLibraryW(w!("d3d12.dll")).unwrap();
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
            windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
        let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter =
            factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).unwrap();
        let device = device.unwrap();
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
            .unwrap();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let filled = |w: u32, h: u32, format, n: u8| {
            upload(
                &device,
                &queue,
                w,
                h,
                format,
                &vec![n; (w * h * 4) as usize],
            )
        };
        let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
        let descs = [
            (w, h, rgba),
            (dw, dh, DXGI_FORMAT_R32_FLOAT),
            (dw, dh, DXGI_FORMAT_R16G16_FLOAT),
        ]
        .map(|(w, h, f)| tex_desc(w, h, f, D3D12_RESOURCE_FLAG_NONE));
        let layout = Layout::of(&device, [&descs[0], &descs[1], &descs[2]]).unwrap();
        let mut work = reserve(&device, layout, out.clone()).unwrap();
        // (Fewer, so that the test is short.)
        work.buffers.truncate(3);
        *WORK.lock().unwrap() = Some(work);
        STATE.store(TAKING, Ordering::SeqCst);
        // Asked for while the headset gives poses.
        for seq in [100u32, 102, 104] {
            head(seq, HEAD);
        }
        let take = |n: u8, size: (u32, u32), seq: u32| {
            let back = filled(size.0, size.1, rgba, n);
            let desc = back.GetDesc();
            let depth = Depth {
                tex: filled(dw, dh, DXGI_FORMAT_R32_FLOAT, n + 1),
                serial: u64::from(n),
                size: (dw, dh),
                used: (dw, dh),
                made: Instant::now(),
                motion: Some(filled(dw, dh, DXGI_FORMAT_R16G16_FLOAT, n + 2)),
                jitter: [0.25, -0.5],
                mv_scale: [1.0, 1.0],
                frame: None,
            };
            let of = Of {
                present: u64::from(n),
                stamp: 7 + u32::from(n) / 10,
                pose_seq: seq,
                head_driven: true,
                eye: 0,
                fov_deg: 80.0,
                aspect: 1.1,
                shift: [0.0, 0.25],
                cam: None,
            };
            run(&device, &queue, |list| {
                let (seen, copied) = (
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                );
                list.ResourceBarrier(&[transition(&back, seen, copied)]);
                record(&device, list, &back, &desc, Some(&depth), of);
                // Without depth there is nothing to check a movement with.
                record(&device, list, &back, &desc, None, of);
            });
            queue.Signal(&fence, u64::from(n)).unwrap();
            sent(&fence, u64::from(n));
        };
        take(10, (w, h), 102);
        take(15, (w / 2, h), 104);
        take(20, (w, h), 104);
        assert_eq!(STATE.load(Ordering::SeqCst), TAKING);
        assert!(armed());
        // Its pose was never given (or long ago).
        take(30, (w, h), 300);
        let until = Instant::now() + Duration::from_secs(20);
        while STATE.load(Ordering::SeqCst) != IDLE {
            assert!(Instant::now() < until, "not written");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!armed() && WORK.lock().unwrap().is_none());
        // Nothing more is taken.
        take(40, (w, h), 104);
    }
    for (k, n) in [10u8, 20, 30].into_iter().enumerate() {
        let at = out.join(format!("{k:02}"));
        let bytes = |name: &str| std::fs::read(at.join(name)).unwrap();
        for (name, size, n) in [
            ("estereo_color_70x30_f28.raw", w * h * 4, n),
            ("estereo_depth_35x15.f32", dw * dh * 4, n + 1),
            ("estereo_motion_35x15.rg16f", dw * dh * 4, n + 2),
        ] {
            let b = bytes(name);
            assert_eq!(b.len(), size as usize, "{name}");
            assert!(b.iter().all(|v| *v == n), "{name} of {k}");
        }
        let text = String::from_utf8(bytes("estereo_info.txt")).unwrap();
        let value = |key: &str| crate::render::tests::info_value(&text, key);
        assert_eq!(value("present"), Some(f32::from(n)));
        assert_eq!(value("stamp"), Some(f32::from(7 + n / 10)));
        assert_eq!(value("pose_seq_now"), Some(104.0));
        assert_eq!(value("shift_y"), Some(0.25));
        assert!(text.contains("jitter = [0.25, -0.5]"), "{text}");
        let posed = text.contains("head_turn = [0.0, 0.6, 0.0, 0.8]\nhead_place = [1.0, 2.0, 3.0]");
        assert_eq!(posed, n != 30, "{text}");
        assert!(!text.to_lowercase().contains("gaze") && !text.contains("eyes"));
    }
    assert!(!out.join("03").exists());
    std::fs::remove_dir_all(&out).unwrap();
}
