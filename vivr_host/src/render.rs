//! Draws a copied game picture into an image of the headset's swapchain: one triangle over the
//! whole target, with the change of colour encoding the two formats need.
//!
//! Everything here runs on the headset thread, on a command queue of its own (the one the OpenXR
//! session was made with), never on the queue Darner presents with.

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::core::{s, w, Interface, HRESULT, PCSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

use crate::capture::Frame;
use crate::log;
use crate::marks::Pieces;

/// Command allocators (and descriptors) the draws rotate through.
const ALLOCATORS: usize = 4;

const SHADER: &str = r#"
// (0.5.17) The picture fades to black over this part of its width/height at its edges (0: off;
// the setting `edge_fade`, put in front of this text as a #define when the shaders are made).
#ifndef EDGE_FADE
#define EDGE_FADE 0.0
#endif
// (0.5.18) Settings put in front as #defines too (ideas from larp-vr's vrstereo.hlsl, GPL-3.0,
// github.com/egaliTechnology/larp-vr, crates/larp-gpu/src/vr/vrstereo.hlsl, v0.9.8):
// DEPTH_NEAREST (`stereo_depth_nearest`): the nearest depth of the 2 x 2 around each point;
// FINE_FILTER (`fine_filter`): Catmull-Rom, or the footprint averaged when made smaller;
#ifndef DEPTH_NEAREST
#define DEPTH_NEAREST 0
#endif
#ifndef FINE_FILTER
#define FINE_FILTER 0
#endif
// (0.5.118) `stereo_quick`: 1 in the shader that makes the same picture of an eye with fewer reads.
// There t1 is the move sideways itself (`ps_shift`) and t2 the most of it around (`ps_around`).
#ifndef QUICK
#define QUICK 0
#endif
// (0.5.123) `stereo_smooth`: 1 in the shaders that make and read the smooth moves (`ps_smooth`). There
// t1 is that picture of moves, `cam_right.xy` the jitter (depth points) and `cam_right.zw` its size.
#ifndef SMOOTH
#define SMOOTH 0
#endif
// (0.5.124) `stereo_steady`: 1 in the shader that keeps those moves still (`ps_steady`).
// How far outside the new moves around the kept ones may lie (0.05: a tenth of a pixel).
#ifndef STEADY_HOLD
#define STEADY_HOLD 0.05
#endif
#ifndef POST_KEEP
#define POST_KEEP 0.95
#endif
#ifndef STEADY
#define STEADY 0
#endif
// (0.5.126) `stereo_whole`: 1 in the shaders where nothing is bent: the moves keep their steps, each at the
// place the steadied moves give (`ps_smooth`, 9). There t1 holds those moves, and the most and the least
// beside each depth point.
#ifndef WHOLE
#define WHOLE 0
#endif
// The near side reaches WHOLE_OUT depth points past its edge, so that its soft rim goes with it. What it takes
// of the background beyond that hangs beside it at its distance, like an aura. (0.5.129) Measured on walking
// people, a hand and poles: with 1.5 the cut was 4 to 5 pixels past the middle of the colour's own edge, with
// 0.5 it is 2, where the rim ends; nearer yet, a thread of the thing stays behind. It begins where the moves
// have gone this part (WHOLE_RIM) of the step; the two sides are looked for WHOLE_X (every second) and WHOLE_Y
// points around.
// (0.5.128) Kept moves go over two or three points from one to the other: looked for 3 points around, the near
// side was sometimes only a part of it, and single pixels in the strip showed the rim again.
#ifndef WHOLE_RIM
#define WHOLE_RIM 0.3
#endif
#ifndef MATTE
#define MATTE 0
#endif
#ifndef WHOLE_OUT
#if MATTE
#define WHOLE_OUT 1.5
#else
#define WHOLE_OUT 0.5
#endif
#endif
#ifndef WHOLE_X
#define WHOLE_X 5
#endif
#ifndef WHOLE_Y
#define WHOLE_Y 2
#endif
// How much nearer (in 2 pixels) a place looked at is than the one before to be the rim of something in front.
// (0.5.129) One pixel, from where a step is whole (`shift_at`): up to three, as for people 4 to 15 m away, the
// strip beside them was not filled but showed their own rim a second time.
#if WHOLE
#ifndef WHOLE_EDGE
#define WHOLE_EDGE 0.5
#endif
#define EDGE (WHOLE_EDGE * cam_forward.z)
#else
#define EDGE edge
#endif
Texture2D src : register(t0);
#if WHOLE
Texture2D<float4> dep : register(t1);
#else
Texture2D<float> dep : register(t1);
#endif
// Alternate-eye stereo: the newest picture drawn for this eye (and its depth).
Texture2D hsrc : register(t2);
Texture2D<float> hdep : register(t3);
SamplerState smp : register(s0);
cbuffer C : register(b0) {
    uint src_linear; uint dst_srgb; uint view; uint steps;
    float eye; float k; float max_shift; float edge;
    float2 depth_used; float inverted; float bars;
    float fill; float fill_margin; float fill_blur; float fill_blur_v;
    // alt: 0 the picture is from between the eyes; 1 it was drawn for this eye (shown as it is);
    // 2 it was drawn for the other eye (moved the whole way, gaps from hsrc when `hist`).
    float alt; float hist; float hist_used_x; float hist_used_y;
    // (0.5.95) For the markers: the camera the interface was drawn for (world, Z up). `cam_right.w`,
    // `cam_forward.w`: the view's tangents to a side and up; `cam_up.w`: there is a memory (t2).
    float4 cam_right; float4 cam_forward; float4 cam_up;
    // (0.5.116) `stereo_car_far`: the depths (1 at the near plane) between which what is seen
    // loses its move sideways: all of it at `flat_from` and nearer, none at `flat_to` and farther
    // (both 0: off).
    // (0.5.117) `stereo_fill_wide` (`fill_wide`): the far side beside a gap is stretched over the
    // gap from this many gap widths (0: off). `stereo_knee` (`knee`): the part of `max_shift`
    // over which the move sideways comes to it softly (0: cut off at it).
    float flat_from; float flat_to; float fill_wide; float knee;
    // (0.5.118) `stereo_quick`: this eye's moves are so many times those in t1; the reach (blocks
    // of depth points) of `ps_around` to the side the ray goes and to the other.
    float quick_scale; float reach_ahead; float reach_behind;
    // `stereo_held`: how much of its move sideways what is in the hands loses (`held_flat`): by the depth, from
    // `held_to`, none of it, to `held_from`, all.
    float held_from; float held_to; float held_flat;
    // How much of the picture's light is taken (blink.rs; 0: none).
    float dim;
    // `sharpen`: CAS sharpening, 0 off to 1.
    float sharp;
};

struct V { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

V vs(uint id : SV_VertexID) {
    V o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

float3 to_linear(float3 c) {
    float3 lo = c / 12.92;
    float3 hi = pow(abs((c + 0.055) / 1.055), 2.4);
    return lerp(lo, hi, step(0.04045, c));
}

float3 to_srgb(float3 c) {
    float3 lo = c * 12.92;
    float3 hi = 1.055 * pow(abs(c), 1.0 / 2.4) - 0.055;
    return lerp(lo, hi, step(0.0031308, c));
}

float3 encode(float3 c) {
    // The target stores what is written as it is (dst_srgb = 0) or encodes it itself (1); the
    // source holds encoded values (src_linear = 0) or linear ones (1).
    if (src_linear != 0 && dst_srgb == 0) c = to_srgb(c);
    if (src_linear == 0 && dst_srgb != 0) c = to_linear(c);
    return c;
}

// (0.5.17) 1 inside, falling to 0 at the picture's edges (idea from larp-vr's window edge fade); less of
// it all while the picture is dimmed.
float edge_fade(float2 uv) {
    if (EDGE_FADE <= 0.0) return 1.0 - dim;
    float2 d = min(uv, 1.0 - uv);
    return (1.0 - dim) * smoothstep(0.0, 1.0, saturate(min(d.x, d.y) / EDGE_FADE));
}

// (0.5.18) 9-tap Catmull-Rom (with bilinear taps): sharper than bilinear when made bigger.
float3 catmull_rom(Texture2D t, float2 uv) {
    float w, h;
    t.GetDimensions(w, h);
    float2 size = float2(w, h);
    float2 p = uv * size - 0.5;
#if QUICK
    // (0.5.118) An eye's rows are the picture's when the two are as high: only one of the three
    // rows below counts then.
    float row = round(p.y);
    if (abs(p.y - row) < 0.002) {
        float x = floor(p.x);
        float g = p.x - x;
        float4 a4 = float4(g * (-0.5 + g * (1.0 - 0.5 * g)), 1.0 + g * g * (-2.5 + 1.5 * g), g * (0.5 + g * (2.0 - 1.5 * g)), g * g * (-0.5 + 0.5 * g));
        float mid = a4.y + a4.z;
        float at = (row + 0.5) / size.y;
        return saturate(t.SampleLevel(smp, float2((x - 0.5) / size.x, at), 0).rgb * a4.x + t.SampleLevel(smp, float2((x + 0.5 + a4.z / mid) / size.x, at), 0).rgb * mid + t.SampleLevel(smp, float2((x + 2.5) / size.x, at), 0).rgb * a4.w);
    }
#endif
    float2 tc = floor(p) + 0.5;
    float2 f = p - floor(p);
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 a = (tc - 1.0) / size;
    float2 b = (tc + w2 / w12) / size;
    float2 d = (tc + 2.0) / size;
    float3 r = (t.SampleLevel(smp, float2(a.x, a.y), 0).rgb * w0.x + t.SampleLevel(smp, float2(b.x, a.y), 0).rgb * w12.x + t.SampleLevel(smp, float2(d.x, a.y), 0).rgb * w3.x) * w0.y;
    r += (t.SampleLevel(smp, float2(a.x, b.y), 0).rgb * w0.x + t.SampleLevel(smp, float2(b.x, b.y), 0).rgb * w12.x + t.SampleLevel(smp, float2(d.x, b.y), 0).rgb * w3.x) * w12.y;
    r += (t.SampleLevel(smp, float2(a.x, d.y), 0).rgb * w0.x + t.SampleLevel(smp, float2(b.x, d.y), 0).rgb * w12.x + t.SampleLevel(smp, float2(d.x, d.y), 0).rgb * w3.x) * w3.y;
    return saturate(r);
}

// (0.5.18) The picture at `uv`; `px`: one target pixel in uv (ddx/ddy, taken at the shader's
// start). Several source pixels in one target pixel: their average (2 x 2 to 4 x 4), no shimmer.
float3 fine(Texture2D t, float2 uv, float2 px) {
    float3 r = float3(0.0, 0.0, 0.0);
    float w, h;
    t.GetDimensions(w, h);
    float2 spp = px * float2(w, h);
    float m = max(spp.x, spp.y);
    if (FINE_FILTER == 0) {
        r = saturate(t.SampleLevel(smp, uv, 0).rgb);
    } else if (m > 1.25) {
        uint n = (uint)clamp(ceil(m), 2.0, 4.0);
        float inv = 1.0 / float(n);
        [loop] for (uint y = 0; y < n; y++) {
            [loop] for (uint x = 0; x < n; x++) {
                float2 o = (float2(float(x) + 0.5, float(y) + 0.5) * inv - 0.5) * px;
                r += saturate(t.SampleLevel(smp, uv + o, 0).rgb);
            }
        }
        r *= inv * inv;
    } else {
        r = catmull_rom(t, uv);
    }
    return r;
}

// (0.5.18) CAS sharpening of `c` (read at `uv`) from its 4 neighbours a pixel (or a footprint) away.
float3 sharpen(Texture2D t, float2 uv, float2 px, float3 c) {
    if (sharp <= 0.0) return c;
    float w, h;
    t.GetDimensions(w, h);
    float2 st = max(1.0 / float2(w, h), px);
    float3 nn = saturate(t.SampleLevel(smp, uv - float2(0.0, st.y), 0).rgb);
    float3 so = saturate(t.SampleLevel(smp, uv + float2(0.0, st.y), 0).rgb);
    float3 we = saturate(t.SampleLevel(smp, uv - float2(st.x, 0.0), 0).rgb);
    float3 ea = saturate(t.SampleLevel(smp, uv + float2(st.x, 0.0), 0).rgb);
    float3 mn = min(c, min(min(nn, so), min(we, ea)));
    float3 mx = max(c, max(max(nn, so), max(we, ea)));
    float3 amp = sqrt(saturate(min(mn, 1.0 - mx) / max(mx, 1e-5)));
    float3 wgt = amp * (-1.0 / lerp(8.0, 5.0, saturate(sharp)));
    return saturate((c + (nn + so + we + ea) * wgt) / (1.0 + 4.0 * wgt));
}

float3 fine_sharp(Texture2D t, float2 uv, float2 px) {
    return sharpen(t, uv, px, fine(t, uv, px));
}

float4 ps(V i) : SV_Target {
    float2 px = abs(float2(ddx(i.uv.x), ddy(i.uv.y)));
    float3 c = fine_sharp(src, i.uv, px);
    return float4(encode(c) * edge_fade(i.uv), 1.0);
}

// The game's interface for its panel: alpha kept. c.alpha mode (`view`): 0 the colour is already
// multiplied by alpha, 1 it is not, 2 alpha counts the other way (1 = see-through). `k`: brightness.
// (0.5.86) For the markers over the world, the interface is drawn again in parts: `steps` 1 its rows
// `depth_used` (from, to) without what is written about a marker, 2 that alone. Its place is `alt`,
// `hist`, `hist_used_x`, `hist_used_y` (left, top, right, bottom), and `fill` how much lower than in
// a 16:9 interface it is. `written`: how much it is there, from the plain edge of its box.
// (0.5.95) `steps` 3: what sticks out over the radar's top (an icon at its edge), for the panel.
float written() {
    float a = 1.0;
    [loop] for (int n = 0; n < 5; n++) {
        float4 c = saturate(src.SampleLevel(smp, float2(0.5415, 0.5 + (n - 2) * 0.04 * fill), 0));
        if (view == 2) c.a = 1.0 - c.a;
        a = min(a, c.a);
    }
    return saturate(a * 8.0);
}

// (0.5.97) What can be done with a marker comes a moment before the box of what is written about it,
// and goes down as the box grows: whether there is anything where its buttons or the box's edge pass.
// Then nothing there is remembered; a part alone would cut the icons in two (0.5.91 to 0.5.95).
bool writing() {
    float a = 0.0;
    [loop] for (int n = 0; n < 72; n++) {
        float x = n % 3 == 0 ? 0.5415 : (n % 3 == 1 ? 0.553 : 0.5565);
        float4 c = saturate(src.SampleLevel(smp, float2(x, 0.5 + (0.01 + (n / 3) * 0.0075) * fill), 0));
        a = max(a, view == 2 ? 1.0 - c.a : c.a);
    }
    return a > 0.0;
}

bool in_card(float2 uv) {
    return uv.x > alt && uv.x < hist_used_x && uv.y > hist && uv.y < hist_used_y;
}

// How much the radar is there: it covers these places whole, or none.
float radar() {
    float a = 1.0;
    [loop] for (int n = 0; n < 6; n++) {
        float2 at = float2(0.04 + 0.08 * (n % 3), depth_used.y + (n < 3 ? 0.04 : 0.14) * fill);
        float4 c = saturate(src.SampleLevel(smp, at, 0));
        if (view == 2) c.a = 1.0 - c.a;
        a = min(a, c.a);
    }
    return saturate(a * 8.0);
}

// The place over the radar's top (`math::radar_top`).
bool over_radar(float2 uv) {
    return uv.x < RADAR_WIDE && uv.y > depth_used.y - RADAR_OVER * fill;
}

// (0.5.95) What the game writes about a marker covers the markers behind it in its picture, over a
// much wider part of the view than it is shown on. So the markers are remembered by the direction
// they were seen in: a picture of all the directions around (yaw across, 120 degrees of pitch down).
static const float TURN = 6.2831853;
static const float PITCHES = 2.0943951;

float4 remembered(float2 uv) {
    float2 t = (uv - 0.5) * 2.0 * float2(cam_right.w, -cam_forward.w);
    float3 d = normalize(cam_forward.xyz + cam_right.xyz * t.x + cam_up.xyz * t.y);
    float2 at = float2(0.5 + atan2(d.x, d.y) / TURN, 0.5 - asin(clamp(d.z, -1.0, 1.0)) / PITCHES);
    return hsrc.SampleLevel(smp, at, 0);
}

// Puts what the interface shows now into that memory; what cannot be seen now stays as it was.
float4 ps_remember(V i) : SV_Target {
    float yaw = (i.uv.x - 0.5) * TURN;
    float pitch = (0.5 - i.uv.y) * PITCHES;
    float3 d = float3(sin(yaw) * cos(pitch), cos(yaw) * cos(pitch), sin(pitch));
    float ahead = dot(d, cam_forward.xyz);
    if (ahead < 0.05) discard;
    float2 t = float2(dot(d, cam_right.xyz), dot(d, cam_up.xyz)) / ahead;
    float2 uv = 0.5 + t / (2.0 * float2(cam_right.w, -cam_forward.w));
    // Not the icons kept at the view's edges, which are of places outside it.
    if (uv.x < 0.05 || uv.x > 0.95 || uv.y < depth_used.x || uv.y > depth_used.y) discard;
    // Nor the marker looked at, which has the ring around it, its icon larger and the distance below
    // until another is (also as the head turns away from it): it stays as it was seen before.
    float2 m = (uv - 0.5) / float2(1.0, fill);
    if (m.x > -0.1 && m.x < 0.06 && m.y > -0.07 && m.y < 0.08) discard;
    if (in_card(uv) && (written() > 0.0 || writing())) discard;
    if (over_radar(uv) && radar() > 0.0) discard;
    float4 c = saturate(src.SampleLevel(smp, uv, 0));
    if (view == 2) c.a = 1.0 - c.a;
    if (view == 1) c.rgb *= c.a;
    return c;
}

// (0.5.106) The game's cinema bars, over and under a cutscene that is seen around the head, would be
// two black stripes in the air. As larp-vr finds them (`is_letterbox_bar` in its vrstereo.hlsl,
// v0.9.42, GPL-3.0): rows black at both sides, over a middle that is not. Changed for this mod: only
// in the rows near the top and the bottom, and what is written on a bar stays: the bar's black is
// taken out from under it, down to what covers the whole picture (a fade to black, a menu).
static const float BARS_REACH = 0.2;

float4 ui_at(float2 uv) {
    float4 c = saturate(src.SampleLevel(smp, uv, 0));
    if (view == 2) c.a = 1.0 - c.a;
    if (view == 1) c.rgb *= c.a;
    return c;
}

float brightest(float4 c) {
    return max(c.r, max(c.g, c.b));
}

// How much black there is on both sides of a row, at the most.
float black_beside(float y) {
    float2 a = float2(0.0, 0.0);
    [loop] for (int n = 0; n < 6; n++) {
        float x = n % 3 == 0 ? 0.015 : (n % 3 == 1 ? 0.05 : 0.12);
        float4 c = ui_at(float2(n < 3 ? x : 1.0 - x, y));
        if (brightest(c) < 0.025) {
            if (n < 3) a.x = max(a.x, c.a);
            else a.y = max(a.y, c.a);
        }
    }
    return min(a.x, a.y);
}

float4 without_bar(float4 c, float y) {
    if (y > BARS_REACH && y < 1.0 - BARS_REACH) return c;
    float everywhere = max(ui_at(float2(0.015, 0.5)).a, ui_at(float2(0.985, 0.5)).a);
    if (black_beside(y) <= everywhere + 0.02) return c;
    c.a = min(c.a, max(brightest(c), everywhere));
    return c;
}

float4 ps_ui(V i) : SV_Target {
    float there = 1.0;
    float behind = 0.0;
    if (steps == 1) {
        i.uv.y = lerp(depth_used.x, depth_used.y, i.uv.y);
        if (in_card(i.uv)) behind = written();
        if (over_radar(i.uv)) there = 1.0 - radar();
    } else if (steps == 2) {
        i.uv = lerp(float2(alt, hist), float2(hist_used_x, hist_used_y), i.uv);
        there = written();
    } else if (steps == 3) {
        i.uv = lerp(float2(0.0, depth_used.y - RADAR_OVER * fill), float2(RADAR_WIDE, depth_used.y), i.uv);
        there = radar();
    }
    if (there <= 0.0) return float4(0.0, 0.0, 0.0, 0.0);
    // (0.5.16) The game's centre reticle: a small round hole in the middle of the interface
    // (`max_shift` here: its radius in heights of the picture; 0 = none).
    if (max_shift > 0.0) {
        float w, h;
        src.GetDimensions(w, h);
        float2 d = (i.uv - 0.5) * float2(w / max(h, 1.0), 1.0);
        if (dot(d, d) < max_shift * max_shift) return float4(0.0, 0.0, 0.0, 0.0);
    }
    float4 c = saturate(src.SampleLevel(smp, i.uv, 0));
    if (view == 2) c.a = 1.0 - c.a;
    if (view == 1) c.rgb *= c.a;
    if (steps == 4) c = without_bar(c, i.uv.y);
    if (behind > 0.0) {
        c *= 1.0 - behind;
        if (cam_up.w > 0.0) c += remembered(i.uv) * behind;
    }
    if (c.a <= 0.0) return float4(0.0, 0.0, 0.0, 0.0);
    float3 straight = saturate(c.rgb / c.a * k);
    return float4(encode(straight) * c.a, c.a) * there;
}

// How far (in widths of the picture) what is seen at `uv` of the game's picture moves sideways
// for one eye: nearer things move more. The depth is the title's own (1 at the near plane, 0 far
// away, when inverted), so the move is the depth times a constant.
//
// The game leaves a black bar at each side of its picture (`bars`, in widths of the picture): the
// depth is of what lies between them. The bars themselves are far away.
// (`stereo_held`) How much the depth `d` (1 at the near plane) is that of something in the hands.
float in_hands(float d) {
    return held_from > held_to ? smoothstep(held_to, held_from, d) : 0.0;
}

// (0.5.116) The depth `d` (1 at the near plane) as it counts for the move sideways: less and less
// of it from `flat_from` to `flat_to`. Nearer things still move more than farther ones. (And with
// `held_flat` none of what is in the hands.)
float flattened(float d) {
    if (held_flat > 0.0) d *= 1.0 - held_flat * in_hands(d);
    if (flat_from <= flat_to) return d;
    return d * saturate((d - flat_to) / (flat_from - flat_to));
}

// (0.5.117) The move sideways `x` kept under `max_shift`. Cut off there, everything nearer than
// one distance has the same move and is seen flat, at that distance. With `knee`, the last part
// of the way to `max_shift` is taken ever more slowly instead and never ends: nearer things
// always move more, only less and less so.
float capped(float x) {
    if (knee <= 0.0) return min(x, max_shift);
    float from = (1.0 - knee) * max_shift;
    if (x <= from) return x;
    float room = max_shift - from;
    return from + room * (1.0 - exp(-(x - from) / room));
}

float shift_of(int2 p, int2 last) {
    float d = dep.Load(int3(p, 0));
    if (DEPTH_NEAREST != 0) {
        // (0.5.18) The game's depth moves by a part of a pixel each frame (TAA): the nearest of
        // the 2 x 2 keeps the edges of near things still.
        float d1 = dep.Load(int3(min(p + int2(1, 0), last), 0));
        float d2 = dep.Load(int3(min(p + int2(0, 1), last), 0));
        float d3 = dep.Load(int3(min(p + int2(1, 1), last), 0));
        d = inverted != 0 ? max(max(d, d1), max(d2, d3)) : min(min(d, d1), min(d2, d3));
    }
    if (inverted == 0) d = 1.0 - d;
    return capped(flattened(saturate(d)) * k);
}

float shift_at(float u, float v) {
    float du = (u - bars) / (1.0 - 2.0 * bars);
    if (du < 0.0 || du > 1.0) return 0.0;
    int2 last = int2(depth_used) - 1;
    int2 p = clamp(int2(float2(du, v) * depth_used), int2(0, 0), last);
#if WHOLE
    // Here or there, and nothing between: on the near side from the place where its soft rim begins.
    float2 at = clamp(float2(du, v) * depth_used + cam_right.xy, 0.5, depth_used - 0.5);
    float s = dep.SampleLevel(smp, at / cam_right.zw, 0).r;
    float2 side = dep.Load(int3(int2(at), 0)).gb;
    float gap = side.x - side.y;
    float there = s - side.y > WHOLE_RIM * gap ? side.x : side.y;
    return lerp(s, there, smoothstep(0.25, 0.5, gap / cam_forward.z)) * quick_scale;
#elif SMOOTH
    float2 at = clamp(float2(du, v) * depth_used + cam_right.xy, 0.5, depth_used - 0.5);
    return dep.SampleLevel(smp, at / cam_right.zw, 0) * quick_scale;
#elif QUICK
    return dep.Load(int3(p, 0)) * quick_scale;
#else
    return shift_of(p, last);
#endif
}

// (0.5.118) `stereo_quick`: the move sideways of each depth point, worked out once and not again
// at each of the places each pixel of each eye looks at.
float4 ps_shift(V i) : SV_Target {
    int2 last = int2(depth_used) - 1;
    return float4(shift_of(min(int2(i.pos.xy), last), last), 0.0, 0.0, 1.0);
}

#if SMOOTH
// (0.5.123) `stereo_smooth`: the move sideways of each depth point, with no step in it. A step tears the
// picture along the depth points, half as fine as the picture, and the tear jumps with the jitter.
// Here near things are made wider by `steps` points, so that their soft rims move with them as one
// piece, and then the moves are blurred over as many: what is behind is stretched beside them.
// Passes (`view`): 0 to 3 are `ps_thin`'s four for three widths at once (x, y, z: `steps` - 1, `steps`
// and `steps` + 1), whose mean is taken, so that nothing goes from thin to not in one picture; 4
// instead of them without `stereo_thin`. 5, 6 wider, across and down; 7, 8 blurred, across and down.
// (0.5.134) `stereo_posts` (`fill_margin` here): a post is a few points wide, and as its width in points changes from row
// to row and with the jitter, it got a third, two thirds or none of its move, in rungs along it that came and went:
// it looked wavy, as over hot air. What is POST_ACROSS points wide for POST_DOWN rows is solid and keeps all of it (w);
// a leaf, a drop, a wire or the dots of a soft edge are not. From the third pass on, y: the moves without `stereo_thin`.
#ifndef POST_ACROSS
#define POST_ACROSS 1 // points to each side, as `steps`
#endif
#ifndef POST_DOWN
#define POST_DOWN 4
#endif
float moved(int2 p) {
    float d = dep.Load(int3(p, 0));
    if (inverted == 0) d = 1.0 - d;
    return capped(flattened(saturate(d)) * k);
}

float4 smooth_in(int2 p, int2 last) {
    p = clamp(p, int2(0, 0), last);
    float4 c = float4(0.0, 0.0, 0.0, 0.0);
    if (view == 0) {
        float m = moved(p);
        c = float4(m, m, m, m);
    } else {
        c = src.Load(int3(p, 0));
    }
    return c;
}

float4 ps_smooth(V i) : SV_Target {
    int2 last = int2(depth_used) - 1;
    int2 p = min(int2(i.pos.xy), last);
    int reach = (int)steps;
    if (view == 4) {
        float plain = moved(p);
        return float4(plain, plain, plain, 1.0);
    }
    int2 dir = (view == 1 || view == 3 || view == 6 || view == 8) ? int2(0, 1) : int2(1, 0);
    float4 c = smooth_in(p, last);
    if (view <= 3) {
        int solid = fill_margin > 0.0 ? (dir.x != 0 ? POST_ACROSS : POST_DOWN) : 0;
        [loop] for (int n = 1; n <= max(reach + 1, solid); n++) {
            float4 a4 = smooth_in(p - dir * n, last);
            float4 b4 = smooth_in(p + dir * n, last);
            float4 m4 = view <= 1 ? min(c, min(a4, b4)) : max(c, max(a4, b4));
            c = float4(n < reach ? m4.x : c.x, n <= reach ? m4.y : c.y, n <= reach + 1 ? m4.z : c.z, n <= solid ? m4.w : c.w);
        }
        if (view == 3) {
            float own = moved(p);
            float o = dot(min(c.rgb, float3(own, own, own)), float3(1.0, 1.0, 1.0) / 3.0);
            if (fill_margin > 0.0) o = max(o, min(c.w, own));
            c = float4(o, own, o, 1.0);
        }
        return c;
    }
    if (view == 9) {
        // (0.5.126) `stereo_whole`: the steadied moves, and the most and the least of them around.
        float2 range = c.xx;
        [unroll] for (int y = -WHOLE_Y; y <= WHOLE_Y; y++) {
            [unroll] for (int x = -WHOLE_X; x <= WHOLE_X; x += 2) {
                float s = smooth_in(p + int2(x, y), last).x;
                range = float2(max(range.x, s), min(range.y, s));
            }
        }
        // The near side goes further out, with its soft rim.
        float2 to = float2(WHOLE_OUT, 0.0);
        float2 mid = float2(p) + 0.5;
        float m0 = max(src.SampleLevel(smp, (mid - to.xy) / cam_right.zw, 0).r, src.SampleLevel(smp, (mid + to.xy) / cam_right.zw, 0).r);
        float m1 = max(src.SampleLevel(smp, (mid - to.yx) / cam_right.zw, 0).r, src.SampleLevel(smp, (mid + to.yx) / cam_right.zw, 0).r);
        // (Slantwise too, or sloping edges and corners are cut nearer than the others.)
        float2 slant = 0.7071 * WHOLE_OUT * float2(1.0, -1.0);
        float m2 = max(src.SampleLevel(smp, (mid - slant.xx) / cam_right.zw, 0).r, src.SampleLevel(smp, (mid + slant.xx) / cam_right.zw, 0).r);
        float m3 = max(src.SampleLevel(smp, (mid - slant.xy) / cam_right.zw, 0).r, src.SampleLevel(smp, (mid + slant.xy) / cam_right.zw, 0).r);
        c.x = max(max(c.x, max(m0, m1)), max(m2, m3));
#if MATTE
        // (`stereo_whole` 4) The moves with no step: three by three of them, the middle ones for more.
        float soft = 0.0;
        [unroll] for (int g = 0; g < 9; g++) {
            int2 o = int2(g % 3 - 1, g / 3 - 1);
            soft += smooth_in(p + o, last).x * (o.x == 0 ? 0.5 : 0.25) * (o.y == 0 ? 0.5 : 0.25);
        }
        return float4(c.x, range, soft);
#else
        return float4(c.x, range, 1.0);
#endif
    }
    float2 m = c.xy;
    if (view <= 6) {
        int wide = view == 5 ? reach : 1;
        [loop] for (int w = 1; w <= wide; w++) {
            m = max(m, max(smooth_in(p - dir * w, last).xy, smooth_in(p + dir * w, last).xy));
        }
        return float4(m, m.x, 1.0);
    }
    // Two plain blurs, one after the other, in one: of `a` and of `b` points to each side.
    int a = view == 7 ? reach / 2 + 1 : 1;
    int b = view == 7 ? reach / 2 : 0;
    float2 sum = m * float(2 * b + 1);
    [loop] for (int q = 1; q <= a + b; q++) {
        float much = float(min(2 * b + 1, a + b - q + 1));
        sum += much * (smooth_in(p - dir * q, last).xy + smooth_in(p + dir * q, last).xy);
    }
    m = sum / float((2 * a + 1) * (2 * b + 1));
    return float4(m, m.x, 1.0);
}
#endif

#if STEADY
// (0.5.124) `stereo_steady`: the smooth moves (t0) kept still from picture to picture. They come from depth
// points whose places change with the jitter, so the bend beside each edge moves a little in every picture,
// the two eyes' opposite ways, like the air over a fire. Here the last picture's moves (t2) are followed
// along the game's motion (t3) and kept to the part `fill`, where the two are about the same; where they
// are not (something uncovered or newly there), the new ones are taken at once. What this makes has no
// jitter in it: the moves at the middles of the points. Only the moves are kept, never the picture.
Texture2D<float2> motion : register(t3);

float4 ps_steady(V i) : SV_Target {
    int2 last = int2(depth_used) - 1;
    float2 at = clamp(i.pos.xy + cam_right.xy, 0.5, depth_used - 0.5);
    float now = src.SampleLevel(smp, at / cam_right.zw, 0).r;
    if (fill <= 0.0) return float4(now, 0.0, 0.0, 1.0);
    // The bend goes with the nearest thing it can be from, twice `steps` points away at the most.
    int2 p = clamp(int2(i.pos.xy), int2(0, 0), last);
    int2 best = p;
    int2 behind = p;
    float most = -1.0;
    float least = 2.0;
    [unroll] for (int y = -2; y <= 2; y += 2) {
        [unroll] for (int x = -2; x <= 2; x++) {
            int2 q = clamp(p + int2(x * (int)steps, y), int2(0, 0), last);
            float d = dep.Load(int3(q, 0));
            if (inverted == 0) d = 1.0 - d;
            if (d > most) { most = d; best = q; }
            if (d < least) { least = d; behind = q; }
        }
    }
    float2 was = i.pos.xy + motion.Load(int3(best, 0)) * cam_forward.xy;
    // (Written so that a motion that is not a number is out too.)
    bool seen = was.x >= 0.5 && was.y >= 0.5 && was.x <= depth_used.x - 0.5 && was.y <= depth_used.y - 0.5;
    // (`stereo_steady_wide`: the picture before was of another width, and its moves are parts of that; `cam_up.x`.)
    if (!seen) return float4(now, 0.0, 0.0, 1.0);
    // (0.5.127) What is kept is held between the least and the most of the new ones around, or nearly: else the
    // moves of what comes closer stay behind by up to 2 pixels for as long as it does, and bend it all.
    float2 range = float2(now, now);
    float plain = now;
    [unroll] for (int b = -1; b <= 1; b++) {
        [unroll] for (int a = -1; a <= 1; a++) {
            float2 s = src.Load(int3(clamp(int2(at) + int2(a, b), int2(0, 0), last), 0)).rg;
            range = float2(min(range.x, s.x), max(range.y, s.x));
            plain = max(plain, s.y);
        }
    }
    float slack = STEADY_HOLD * cam_forward.z;
    // (0.5.134) With `stereo_posts` (`fill_margin`): where `stereo_thin` took some of a move (`taken`), how much it takes
    // changes with every picture, by more than is between the least and the most. There what is kept goes up to
    // the move the thing has without it, and more of it is kept, however much the new one differs.
    float taken = 0.0;
    if (fill_margin > 0.0) {
        taken = saturate((plain - range.y) / (2.0 * slack));
        range.y = max(range.y, plain);
    }
    // (Bilinear reads, one after the other for many pictures, would wash the bend out as the head turns.)
    float old = clamp(catmull_rom(hsrc, was / cam_right.zw).r * cam_up.x, range.x - slack, range.y + slack);
    // (With `stereo_whole` the two differ by a whole step right at an edge, and that is all there is to it.)
    // (0.5.128) Beside something that moves by itself half as much at most: the game's motion is a part of a pixel
    // off there, which adds up in what is kept, until the cut lies in the soft rim of a passing car.
    float2 apart = (motion.Load(int3(best, 0)) - motion.Load(int3(behind, 0))) * cam_forward.xy;
    float whole_keep = lerp(fill, min(fill, 0.5), saturate((length(apart) - 0.5) / 1.5));
    float keep = cam_forward.w > 0.0 ? whole_keep : lerp(fill, max(fill, POST_KEEP), taken) * max(taken, saturate(2.0 - abs(old - now) / max(cam_forward.z, 1e-6)));
    return float4(lerp(now, old, keep), 0.0, 0.0, 1.0);
}
#endif

// (0.5.118) The most of it in each block of depth points (t0: the moves), and then (t0: that) in
// and beside each block: from the block to `reach_ahead` blocks right of it (x) and left of it
// (y), to `reach_behind` right (z) and left (w). Where that is little, an eye's ray need not be
// walked from the nearest there can be, nor the rim of something near looked for.
static const int BLOCK = 4;

float4 ps_block(V i) : SV_Target {
    int2 last = int2(depth_used) - 1;
    int2 p = int2(i.pos.xy) * BLOCK;
    float most = 0.0;
#if SMOOTH
    // The places read there lie between points and beside them (the jitter): up to two farther.
    [loop] for (int sy = -2; sy < BLOCK + 2; sy++) {
        [loop] for (int sx = -2; sx < BLOCK + 2; sx++) {
#if WHOLE
            most = max(most, src.Load(int3(clamp(p + int2(sx, sy), int2(0, 0), last), 0)).g);
#else
            most = max(most, src.Load(int3(clamp(p + int2(sx, sy), int2(0, 0), last), 0)).r);
#endif
        }
    }
#endif
    [unroll] for (int y = 0; y < BLOCK; y++) {
        [unroll] for (int x = 0; x < BLOCK; x++) {
            most = max(most, src.Load(int3(min(p + int2(x, y), last), 0)).r);
        }
    }
    return float4(most, 0.0, 0.0, 1.0);
}

float4 ps_around(V i) : SV_Target {
    int2 p = int2(i.pos.xy);
    int last = (int(depth_used.x) - 1) / BLOCK;
    int ahead = (int)reach_ahead;
    int behind = (int)reach_behind;
    int far = max(ahead, behind);
    float own = src.Load(int3(p, 0)).r;
    float4 most = float4(own, own, own, own);
    [loop] for (int n = 1; n <= far; n++) {
        float a = src.Load(int3(min(p.x + n, last), p.y, 0)).r;
        float b = src.Load(int3(max(p.x - n, 0), p.y, 0)).r;
        if (n <= ahead) most.xy = max(most.xy, float2(a, b));
        if (n <= behind) most.zw = max(most.zw, float2(a, b));
    }
    return most;
}

float4 around(float u, float v) {
    int2 last = int2(depth_used) - 1;
    float du = (u - bars) / (1.0 - 2.0 * bars);
    int2 p = clamp(int2(float2(du, v) * depth_used), int2(0, 0), last);
    return hsrc.Load(int3(p / BLOCK, 0)) * quick_scale;
}

// The same for this eye's own last picture (its depth, as it was drawn).
float hist_shift_at(float u, float v) {
    float du = (u - bars) / (1.0 - 2.0 * bars);
    if (du < 0.0 || du > 1.0) return 0.0;
    float2 used = float2(hist_used_x, hist_used_y);
    int2 last = int2(used) - 1;
    int2 p = clamp(int2(float2(du, v) * used), int2(0, 0), last);
    float d = hdep.Load(int3(p, 0));
    if (DEPTH_NEAREST != 0) {
        float d1 = hdep.Load(int3(min(p + int2(1, 0), last), 0));
        float d2 = hdep.Load(int3(min(p + int2(0, 1), last), 0));
        float d3 = hdep.Load(int3(min(p + int2(1, 1), last), 0));
        d = inverted != 0 ? max(max(d, d1), max(d2, d3)) : min(min(d, d1), min(d2, d3));
    }
    if (inverted == 0) d = 1.0 - d;
    return capped(flattened(saturate(d)) * k);
}

// (0.5.116) `stereo_thin`: the depth without what is near and thin. A wire against the sky, a drop
// on a windscreen, the dots of a dithered edge have depth points of their own, a few across and
// with holes; each is moved as a near thing and leaves a gap behind it, so each eye sees it in
// pieces that change from frame to frame. Four passes over the depth (t0: the pass before, t1 the
// game's): the farthest of `steps` points to each side, across and then down (what is narrower is
// gone), then the nearest the same way (what is left has its size again), and never nearer than
// the game's. `view`: 0 the farthest, 1 the nearest, 2 the nearest and the game's; `src_linear`:
// down. What is thin then moves with what is behind it.
float4 ps_thin(V i) : SV_Target {
    int2 last = int2(depth_used) - 1;
    int2 p = min(int2(i.pos.xy), last);
    int2 dir = src_linear != 0 ? int2(0, 1) : int2(1, 0);
    bool least = (view == 0) == (inverted != 0);
    float d = src.Load(int3(p, 0)).r;
    [loop] for (int n = 1; n <= (int)steps; n++) {
        float a = src.Load(int3(clamp(p - dir * n, int2(0, 0), last), 0)).r;
        float b = src.Load(int3(clamp(p + dir * n, int2(0, 0), last), 0)).r;
        d = least ? min(d, min(a, b)) : max(d, max(a, b));
    }
    if (view == 2) {
        float own = dep.Load(int3(p, 0));
        d = inverted != 0 ? min(d, own) : max(d, own);
    }
    return float4(d, 0.0, 0.0, 1.0);
}

#if MATTE
// (0.5.130) `stereo_whole` 4. What is a near thing's and what is not comes from the moves alone, and only
// `own_move` and `edge_by` say so: a mask of the game's own (people in its stencil) would go in there.
// RIM: how far out of the edge the game's picture is clear of it, in its pixels (its soft rim is 2 of them).
#ifndef RIM
#define RIM 3.5
#endif
float3 seen_at(float2 uv) { return saturate(src.SampleLevel(smp, uv, 0).rgb); }

float over(float d) { return 1.0 / (1.0 + exp(1.3 * d)); }

float2 points_at(float2 uv) {
    return clamp(float2((uv.x - bars) / (1.0 - 2.0 * bars), uv.y) * depth_used + cam_right.xy, 0.5, depth_used - 0.5);
}

// How what is at `uv` itself moves. (`shift_at` is widened round near things, so what is clear of their rim would
// be told as near.)
float own_move(float2 uv) { return dep.SampleLevel(smp, points_at(uv) / cam_right.zw, 0).a * quick_scale; }

// The near thing's edge by `uv`: how far outside it that is (`d`, pixels of the game's picture), which way out is
// (`n`), how much of the near thing the moves alone say there is (`t`), and where between the two distances what is
// right outside it lies (`beyond`, 0 the far one). Returns how sure that is: a wire or a leaf, or a thing between
// the two distances, has no near side on one side and no far one on the other.
float edge_by(float2 uv, float2 side, float2 size, out float d, out float2 n, out float t, out float beyond) {
    float2 one = 1.0 / cam_right.zw;
    float2 at = points_at(uv) * one;
    float gap = side.x - side.y;
    t = (dep.SampleLevel(smp, at, 0).a - side.y) / gap;
    float2 to = float2(dep.SampleLevel(smp, at - float2(one.x, 0.0), 0).a - dep.SampleLevel(smp, at + float2(one.x, 0.0), 0).a,
                       dep.SampleLevel(smp, at - float2(0.0, one.y), 0).a - dep.SampleLevel(smp, at + float2(0.0, one.y), 0).a) / gap;
    float l = length(to);
    n = l > 0.01 ? to / l : float2(0.0, 0.0);
    d = -1.02 * log(clamp(t, 0.012, 0.988) / (1.0 - clamp(t, 0.012, 0.988)));
    beyond = t;
    if (l <= 0.01) return 0.0;
    // (Once more from the edge itself, where it is told best, and what is on both sides of that.)
    float2 by = uv - n * d / size;
    float2 off = n * 4.0 / size;
    float m = clamp((dep.SampleLevel(smp, points_at(by) * one, 0).a - side.y) / gap, 0.05, 0.95);
    d -= 1.02 * log(m / (1.0 - m));
    float within = (dep.SampleLevel(smp, points_at(by - off) * one, 0).a - side.y) / gap;
    beyond = (dep.SampleLevel(smp, points_at(by + off) * one, 0).a - side.y) / gap;
    float past = (dep.SampleLevel(smp, points_at(by + 2.0 * off) * one, 0).a - side.y) / gap;
    // (Nor is it sure where what is behind is not one thing, as between a steering wheel and the bonnet.)
    float steps = abs(past - beyond) * gap * quick_scale * size.x;
    return smoothstep(0.35, 0.65, within) * smoothstep(0.35, 0.65, 1.0 - beyond)
           * (1.0 - smoothstep(0.75, 1.5, steps));
}

// What is behind the near thing at `uv`: the picture where that is clear of it, else what is as far beyond the
// end of its rim. `from` is a place beside it on the same row, `d` and `n` what `edge_by` says there; `far_move`:
// how what is behind it moves, and what moves by `apart` more or less is something else.
// The farther in, the softer: what is there is a guess, and hard detail in it stands out and flickers.
float3 behind(float2 uv, float2 from, float d, float2 n, float2 size, float far_move, float apart) {
    float there = d + (uv.x - from.x) * size.x * n.x;
    float2 to = uv + n * 2.0 * max(RIM - there, 0.0) / size;
    [branch] if (abs(own_move(to) - far_move) >= apart) {
        // (The near thing goes round it, as between two fingers: along the row, or the place beside it.)
        float2 beside = from + n * max(RIM - d, 0.0) / size;
        to = beside - float2(0.5 * (uv.x - from.x), 0.0);
        if (abs(own_move(to) - far_move) >= apart) to = beside;
        if (abs(own_move(to) - far_move) >= apart) to = from;
    }
    float2 o = lerp(0.2, 1.1, saturate((RIM - there) / 10.0)) / size;
    return 0.25 * (seen_at(to + o * float2(0.4, 1.0)) + seen_at(to + o * float2(1.0, -0.4))
                   + seen_at(to - o * float2(0.4, 1.0)) + seen_at(to - o * float2(1.0, -0.4)));
}

// How much of the near thing there is at `uv`, and what it and the background are there.
float much_near(float2 uv, float d, float2 n, float2 size, float3 c, out float3 near_c, out float3 far_c) {
    near_c = far_c = c;
    n /= size;
    float3 f[2] = { seen_at(uv - n * (d + 3.5)), seen_at(uv - n * (d + 6.5)) };
    float3 b[2] = { seen_at(uv + n * (3.5 - d)), seen_at(uv + n * (6.5 - d)) };
    float plain = over(d);
    float best = 1e9;
    float a = plain;
    [unroll] for (int k = 0; k < 4; k++) {
        float3 fk = f[k & 1], bk = b[k >> 1];
        float3 v = fk - bk;
        float vv = dot(v, v);
        float ak = saturate(dot(c - bk, v) / max(vv, 1e-5));
        float3 off = c - lerp(bk, fk, ak);
        ak = lerp(plain, ak, vv / (vv + 0.01));
        float cost = dot(off, off) + 0.05 * vv * (ak - plain) * (ak - plain);
        if (cost < best) { best = cost; a = ak; near_c = fk; far_c = bk; }
    }
    return clamp(a, over(d + 2.5), over(d - 2.5));
}
#endif

// One eye's picture made from the game's (drawn from between the eyes) and its depth. For each
// point of the eye's picture, a ray is walked from near to far along the row: at move `s` it is
// over the game's picture at u + eye * s, and it has reached what is seen there once that thing's
// own move is at least `s`.
float4 ps_stereo(V i) : SV_Target {
    float u = i.uv.x;
    float v = i.uv.y;
    float2 px = abs(float2(ddx(i.uv.x), ddy(i.uv.y)));
    if (alt == 4.0) {
        // (0.5.19) PureDark AFW: this eye's picture made from the other eye's frame (hsrc),
        // without the side bars (hist_used_x: the bar, in widths of the picture).
        float b = hist_used_x;
        float du = (u - b) / max(1.0 - 2.0 * b, 1e-3);
        float3 o = float3(0.0, 0.0, 0.0);
        if (du >= 0.0 && du <= 1.0) {
            o = fine_sharp(hsrc, float2(du, v), px * float2(1.0 / max(1.0 - 2.0 * b, 1e-3), 1.0));
            // (0.5.20) Where the frame's camera saw nothing (the band at the side, the gap behind
            // near things: the plugin's own coverage, t1 = its alpha), this eye's own last real
            // picture (t0) instead of the plugin's stretched fill (hist_used_y: there is one).
            if (hist_used_y > 0.5) {
                float cov = dep.SampleLevel(smp, float2(du, v), 0);
                float keep = smoothstep(0.2, 0.8, cov);
                if (keep < 1.0) o = lerp(fine_sharp(src, i.uv, px), o, keep);
            }
        }
        return float4(encode(saturate(o)) * edge_fade(i.uv), 1.0);
    }
    if (alt == 1.0 || alt == 3.0) {
        // Drawn from this eye (3: its own last picture, pure alternate eyes): nothing to move,
        // no gap.
        float3 o = alt == 3.0 ? fine_sharp(hsrc, i.uv, px) : fine_sharp(src, i.uv, px);
        o = encode(saturate(o));
        if (view == 1) {
            float g = shift_at(u, v) / max(max_shift, 1e-6);
            o = float3(g, g, g);
            if (dst_srgb != 0) o = to_linear(o);
        }
        return float4(o * edge_fade(i.uv), 1.0);
    }
    float found = 0.0;
    // In the gap behind a rim: the far side's own move there (else -1).
    float rim_d = -1.0;
#if MATTE
    // Where that rim ends, as `found`.
    float edge_at = 0.0;
#endif
    // (0.5.117) `stereo_fill_wide`: the gap was filled with the far side stretched; the ray came
    // to a surface (no gap).
    bool stretched = false;
    bool walked = false;
    float sp = max_shift;
    uint first = 1;
#if QUICK
    // Nothing is met before the most there is on the way: the walk starts at its last place
    // before that.
    float4 near_by = around(u, v);
    float before = (max_shift - (eye > 0.0 ? near_by.x : near_by.y)) * float(steps) / max_shift - 0.01;
    uint skip = (uint)clamp(before, 0.0, float(steps - 1));
    first = skip + 1;
    sp = max(max_shift - max_shift / float(steps) * float(skip), 0.0);
#endif
    float dp = shift_at(u + eye * sp, v);
    if (dp >= sp) {
        found = sp; // nearer than the nearest this is made for: shown at that nearest
    } else {
        float st = max_shift / float(steps);
        [loop] for (uint n = first; n <= steps; n++) {
            float s = max(max_shift - st * float(n), 0.0);
            float dc = shift_at(u + eye * s, v);
            if (dc >= s) {
#if SMOOTH && !WHOLE
                // These moves have no step in them: the ray meets them at one place, which is looked for. (Halfway
                // between two looks, or the rim taken for a step, the stretched strip beside something near came out
                // as a comb: on the ramp there the picture goes by many times as slowly as the looks.)
                {
                    float lo = s;
                    float hi = sp;
                    float flo = dc - s;
                    float fhi = dp - sp;
                    [branch] if (dc - dp > 0.25 * (sp - s)) {
                        [unroll] for (int j = 0; j < 4; j++) {
                            float m = 0.5 * (lo + hi);
                            float fm = shift_at(u + eye * m, v) - m;
                            if (fm >= 0.0) { lo = m; flo = fm; } else { hi = m; fhi = fm; }
                        }
                    }
                    found = lo + (hi - lo) * flo / max(flo - fhi, 1e-7);
                }
#else
                if (dc - dp > EDGE) {
                    // The ray went behind the rim of something nearer: this eye sees past it
                    // what the game's picture does not have. The rim is looked for, and what is
                    // beside it (farther) is shown: mirrored at the rim (fill 1), repeated
                    // (fill 0) or in between, `fill_margin` past the rim.
                    float lo = s;
                    float hi = sp;
                    float dhi = dp;
                    float dlo = dc;
                    for (int j = 0; j < 5; j++) {
                        float m = 0.5 * (lo + hi);
                        float dm = shift_at(u + eye * m, v);
                        if (dm - dhi > 0.5 * EDGE) { lo = m; dlo = dm; } else { hi = m; dhi = dm; }
                    }
#if SMOOTH && !WHOLE
                    // (0.5.123) Hardly any gap is left, and a narrow one: the far side beside it.
                    found = hi;
                    rim_d = dhi;
                    stretched = true;
#else
                    float g = max(hi - dhi, 0.0);
#if MATTE
                    edge_at = hi;
#endif
                    found = max(hi + fill_margin + fill * g, dhi);
                    rim_d = dhi;
                    if (fill_wide > 0.0) {
                        // (0.5.117) The far side stretched over the gap: this far from the near
                        // thing's edge (`t`, of a gap `gap` wide), what is `t` times the stretch
                        // past the rim. The far side beside the gap goes on from there (below).
                        float gap = max(dlo - dhi, 1e-6);
                        float wide = fill_wide * gap;
                        float t = clamp(dlo - hi, 0.0, gap);
                        float past = min(fill_margin, 0.5 * wide);
                        found = hi + past + t * (wide - past) / (gap + wide);
                        stretched = true;
                    }
#endif
                } else {
                    float fc = dc - s;
                    float fp = dp - sp;
                    found = s + (sp - s) * fc / max(fc - fp, 1e-7);
                    walked = true;
                }
#endif
                break;
            }
            sp = s;
            dp = dc;
        }
    }
    if (fill_wide > 0.0 && walked) {
        // (0.5.117) Beside a gap, on its far side: is there the rim of something nearer within
        // `fill_wide` widths of its gap, towards it? As far as the widest gap reaches, one depth
        // point at a time (two with DEPTH_NEAREST, which reads two across at each place). Then
        // this is part of what is stretched over the gap.
        float at = (DEPTH_NEAREST != 0 ? 2.0 : 1.0) / depth_used.x;
        int most = (int)min(ceil(fill_wide * max_shift / at), 64.0);
#if QUICK
        // No gap is wider than the most there is on that side makes it, nor any looked for beyond.
        near_by = around(u + eye * found, v);
        float widest = (eye > 0.0 ? near_by.w : near_by.z) - found;
        most = widest > EDGE ? min(most, (int)(fill_wide * widest / at + 1.01)) : 0;
#endif
        float back = 0.0;
        [loop] for (int q = 1; q <= most; q++) {
            float sg = at * float(q);
            float dq = shift_at(u + eye * (found - sg), v);
            float gap = dq - found;
            if (gap > EDGE) {
                if (sg - at < fill_wide * gap) {
                    float lo = back;
                    float hi = sg;
                    float dn = dq;
                    for (int j = 0; j < 4; j++) {
                        float m = 0.5 * (lo + hi);
                        float dm = shift_at(u + eye * (found - m), v);
                        if (dm - found > 0.5 * EDGE) { hi = m; dn = dm; } else { lo = m; }
                    }
                    gap = max(dn - found, 1e-6);
                    float wide = fill_wide * gap;
                    if (lo < wide) {
                        float past = min(fill_margin, 0.5 * wide);
                        found = found - lo + past + (gap + lo) * (wide - past) / (gap + wide);
                    }
                }
                break;
            }
            back = sg;
        }
    }
    // (0.5.18) Away from the gaps: the fine reading and the sharpening (not in a gap's fill).
    // (0.5.117) Nor is the far side stretched over a gap a fill: it is read as the rest.
    float3 c = (rim_d < 0.0 || stretched) ? fine_sharp(src, float2(u + eye * found, v), px) : saturate(src.SampleLevel(smp, float2(u + eye * found, v), 0).rgb);
    bool real = false;
    if (alt == 2.0 && hist != 0.0 && rim_d >= 0.0) {
        // In the gap: what this eye really saw there in its own last picture, when that was the
        // far side (not the near thing, which may have moved since).
        if (hist_shift_at(u, v) - rim_d <= EDGE) {
            c = saturate(hsrc.SampleLevel(smp, i.uv, 0).rgb);
            real = true;
        }
    }
    if (!real && !stretched && fill_blur > 0.0 && rim_d >= 0.0) {
        // The gap blurred: 3 x 3 places `fill_blur` apart around a point one step farther from
        // the rim, leaving out any nearer than the far side (the near thing stays out of it).
        float cu = u + eye * (found + fill_blur);
        float3 sum = float3(0.0, 0.0, 0.0);
        float n = 0.0;
        [unroll] for (int ty = -1; ty <= 1; ty++) {
            [unroll] for (int tx = -1; tx <= 1; tx++) {
                float2 t = float2(cu + eye * float(tx) * fill_blur, v + float(ty) * fill_blur_v);
                if (shift_at(t.x, t.y) - rim_d <= EDGE) {
                    sum += saturate(src.SampleLevel(smp, t, 0).rgb);
                    n += 1.0;
                }
            }
        }
        if (n > 0.0) c = sum / n;
    }
#if MATTE
    // The rim of something near, soft in the game's picture: it is part of it and part of what was behind it
    // there. Here it is over what is behind it for this eye.
    {
        float2 q = float2(u + eye * (rim_d < 0.0 ? found : edge_at + 0.5 * cam_forward.z), v);
        float2 side = dep.Load(int3(int2(points_at(q)), 0)).gb;
        float gap = side.x - side.y;
        float2 size, n;
        src.GetDimensions(size.x, size.y);
        float apart = clamp(0.25 * gap * quick_scale, 0.75 / size.x, 1.5 / size.x);
        [branch] if (rim_d >= 0.0) {
            // (A strip this eye sees and the game's picture does not show.)
            float d, t, beyond;
            if (gap < 0.5 * cam_forward.z || edge_by(q, side, size, d, n, t, beyond) < 0.5) { n = float2(eye, 0.0); d = RIM; }
            c = behind(float2(u + eye * rim_d, v), q, d, n, size, rim_d, apart);
        } else if (gap > 0.5 * cam_forward.z) {
            [branch] if (shift_at(q.x, v) > (side.y + 0.5 * gap) * quick_scale) {
                float d, t, beyond;
                float sure = edge_by(q, side, size, d, n, t, beyond);
                [branch] if (d > -6.0) {
                    float3 near_c = c, far_c = c;
                    float a = smoothstep(0.08, 0.2, t);
                    [branch] if (sure > 0.0) a = lerp(a, much_near(q, d, n, size, c, near_c, far_c), sure);
                    [branch] if (a < 0.995) {
                        // (Among wires and leaves no way is out: what is behind is shown where it is clear, else
                        // the picture stays as it is.)
                        if (sure < 0.5) { n = float2(0.0, 0.0); d = RIM; }
                        float far_move = (side.y + clamp(lerp(min(t, beyond), beyond, sure), 0.0, 0.4) * gap) * quick_scale;
                        float3 back = behind(float2(u + eye * far_move, v), q, d, n, size, far_move, apart);
                        float3 mixed = a * (c - (1.0 - a) * far_c) + (1.0 - a) * (a * near_c + back);
                        c = saturate(lerp(a * c + (1.0 - a) * back, mixed, sure));
                    }
                }
            }
        }
    }
#endif
    c = encode(c);
    if (view == 1) {
        // The depth as the eye would use it: white near, black far.
        float g = shift_at(u, v) / max(max_shift, 1e-6);
        c = float3(g, g, g);
        if (dst_srgb != 0) c = to_linear(c);
    }
    return float4(c * edge_fade(i.uv), 1.0);
}
#if MARK
// `marks_behind`: one piece of a ring of light at a place for a hand or of a hotwire's wires (marks.rs `Piece`), drawn
// into an eye's picture once that is made, and covered by what is nearer there. t1 is the game's own depth, whatever
// the eyes read. `cam_right`: the jitter (depth points) and the view's tangents to a side and up; `cam_forward`: the
// piece's middle, or where a wire begins (m from the game's camera: right, up, ahead), and its size; `cam_up`: its
// look, the near plane (m), the view's shift.
#define MARK_TO float3(hist, hist_used_x, hist_used_y)
#define MARK_BY fill
#define MARK_LEAN fill_margin
#define MARK_SOFT fill_blur
#define MARK_LEAST fill_blur_v
#define MARK_FADE alt

float move_of(float d) { return capped(flattened(saturate(d)) * k); }

// The way (1 m ahead) that this eye sees at `uv` in what is moved by `own` for it.
float3 way_at(float2 uv, float own) {
    float2 t = float2(2.0 * (uv.x + eye * own) - 1.0, 1.0 - 2.0 * uv.y);
    return float3((t + cam_up.zw) * cam_right.zw, 1.0);
}

// How much is nearer than `z` (m) among the nine depth points round `at`, the middle ones for more, and moved by `s`
// for this eye, as what it sees there is (`apart`: from one look to the next).
float nearer(float2 at, float z, float s, float apart) {
    int2 last = int2(depth_used) - 1;
    int2 p = int2(floor(at));
    float2 f = at - floor(at) - 0.5;
    float2 before = 0.5 * (0.5 - f) * (0.5 - f);
    float2 after = 0.5 * (0.5 + f) * (0.5 + f);
    float2 amid = 1.0 - before - after;
    float sum = 0.0;
    [unroll] for (int y = -1; y <= 1; y++) {
        [unroll] for (int x = -1; x <= 1; x++) {
            float d = dep.Load(int3(clamp(p + int2(x, y), int2(0, 0), last), 0));
            if (inverted == 0) d = 1.0 - d;
            float much = (x < 0 ? before.x : (x > 0 ? after.x : amid.x)) * (y < 0 ? before.y : (y > 0 ? after.y : amid.y));
            sum += much * saturate((z - cam_up.y / max(d, 1e-6)) / MARK_SOFT) * saturate(1.5 - abs(move_of(d) - s) / apart);
        }
    }
    return sum;
}

float4 ps_mark(V i) : SV_Target {
    float3 mid = cam_forward.xyz;
    float size = cam_forward.w;
    int look = (int)(cam_up.x + 0.5);
    // One pixel of the eye, 1 m ahead (m).
    float pixel = abs(ddy(i.uv.y)) * 2.0 * cam_right.w;
    float own = move_of(cam_up.y / mid.z);
    float z;
    float4 c;
    if (look >= 3) {
        // A wire: round, lit along its upper side, as `marks::wire_pixel` paints it. It may come towards the eyes, and
        // each place of it has its own move.
        float3 run = MARK_TO - mid;
        float whole = length(run);
        float3 x = run / max(whole, 1e-6);
        float3 at = mid + 0.5 * run;
        float3 ray = float3(0.0, 0.0, 1.0);
        [unroll] for (int j = 0; j < 3; j++) {
            own = move_of(cam_up.y / at.z);
            ray = way_at(i.uv, own);
            float b = dot(ray, x);
            float l = dot(ray, ray);
            float t = (b * dot(ray, mid) - l * dot(x, mid)) / max(l - b * b, 1e-6);
            at = mid + x * clamp(t, 0.0, whole);
        }
        float3 beside = cross(ray, x);
        float side = clamp(dot(mid, beside) / max(length(beside), 1e-6) / size, -1.0, 1.0);
        float off = length(cross(ray, at)) / length(ray) / size;
        float cover = saturate((1.0 - off) * min(4.0, size / (pixel * at.z)));
        float light = clamp(1.0 - (side + 0.25) * (side + 0.25), 0.25, 1.0);
        float3 paint = look == 3 ? float3(235.0, 30.0, 25.0)
            : (look == 4 ? float3(30.0, 200.0, 60.0)
            : (look == 5 ? float3(205.0, 120.0, 60.0) : float3(255.0, 235.0, 170.0)));
        c = float4(paint / 255.0 * light * cover, cover);
        z = at.z - MARK_BY;
    } else {
        // Flat, and turned to the eyes.
        float3 ray = way_at(i.uv, own);
        float ahead = dot(mid, mid) / max(dot(ray, mid), 1e-6);
        float3 from = ray * ahead - mid;
        float off = length(from);
        z = ahead - (MARK_BY + MARK_LEAN * off);
        if (look == 2) {
            // The spark, as `marks::wire_pixel` paints it.
            float r = off / size;
            float rays = pow(abs(cos(4.0 * atan2(from.y, from.x + 1e-6))), 6.0);
            float a = saturate((1.0 - r) * (0.25 + 0.75 * rays) + max(0.45 - r, 0.0) * 2.0);
            a = r < 1.0 ? a : 0.0;
            c = float4(float3(255.0, 255.0 - 60.0 * r, 255.0 - 190.0 * r) / 255.0 * a, a);
        } else {
            // A ring, as `marks::pixels` paints it: 48 from the middle, each pixel of the eye `wide` of those.
            float r = off / size * 48.0;
            float wide = max(pixel * ahead / size * 48.0, 1.0);
            float band = saturate((5.5 - abs(r - 48.0)) / wide + 0.5);
            band = max(band, look == 1 ? saturate((29.5 - r) / wide + 0.5) * 0.45 : saturate((6.5 - r) / wide + 0.5));
            float rim = saturate((62.0 - r) / 14.0) * (1.0 - band) * saturate((13.5 - abs(r - 48.0)) / wide + 0.5) * 0.45;
            float3 paint = look == 1 ? float3(70.0, 255.0, 110.0) : float3(255.0, 176.0, 32.0);
            c = float4(paint / 255.0 * band, saturate(band + rim));
        }
    }
    if (c.a <= 0.0) discard;
    // What this eye sees here is at one of the places from the piece's own move to the largest: one look a depth point.
    float across = depth_used.x / (1.0 - 2.0 * bars);
    float room = max(max_shift - own, 0.0);
    float points = room * across;
    int looks = points < 0.25 ? 0 : (int)min(ceil(points), 12.0);
    float apart = max(room / float(max(looks, 1)), 1.0 / across);
    float covered = 0.0;
    [loop] for (int n = 0; n <= looks; n++) {
        float s = own + room * float(n) / float(max(looks, 1));
        float2 at = float2((i.uv.x + eye * s - bars) * across, i.uv.y * depth_used.y) + cam_right.xy;
        covered = max(covered, nearer(at, z, s, apart));
    }
    float seen = MARK_FADE * (1.0 - saturate(covered) * (1.0 - MARK_LEAST));
    if (seen <= 0.0) discard;
    return float4(encode(c.rgb) * edge_fade(i.uv), c.a) * seen;
}
#endif
"#;

/// The source holds linear values (the others the title presents with hold encoded ones).
pub(crate) fn is_linear_source(format: DXGI_FORMAT) -> bool {
    format == DXGI_FORMAT_R16G16B16A16_FLOAT
}

/// A plain 2D shader view of `format`.
pub(crate) fn srv_desc(format: DXGI_FORMAT) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
                PlaneSlice: 0,
                ResourceMinLODClamp: 0.0,
            },
        },
    }
}

/// The target encodes what is written to it.
pub(crate) fn is_srgb_target(format: DXGI_FORMAT) -> bool {
    format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB || format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
}

struct Targets {
    /// The runtime's images (ours to draw into between acquire and release).
    images: Vec<ID3D12Resource>,
    heap: ID3D12DescriptorHeap,
    rtv_size: usize,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
    pso: ID3D12PipelineState,
}

/// `stereo_held`: what is done with the gun, the hands and the arms, told by their depth alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Held {
    /// The depths (1 at the near plane) from which they lose all they do and at which nothing does.
    pub depths: (f32, f32),
    /// 0 to 1: how much of their move sideways they lose.
    pub flat: f32,
}

impl Held {
    /// The shader's constants, from 39 on.
    fn constants(&self) -> [(usize, f32); 3] {
        [
            (39, self.depths.0),
            (40, self.depths.1),
            (41, self.flat.clamp(0.0, 1.0)),
        ]
    }
}

/// How one eye's picture is made from the game's picture and its depth.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stereo {
    /// The move sideways (in widths of the picture) of something at depth 1, for one eye.
    pub k: f32,
    /// The largest move (nearer things are shown at this one's distance).
    pub max_shift: f32,
    /// Places along the row looked at.
    pub steps: u32,
    /// The title's depth is 1 at the near plane.
    pub inverted: bool,
    /// Show the depth instead of the picture (to check it).
    pub show_depth: bool,
    /// The black bar the game leaves at each side of its picture, in widths of the picture: the
    /// depth covers what lies between the two.
    pub bars: f32,
    /// What fills the gap beside a rim: 1 the far side mirrored at the rim, 0 the far side by the
    /// rim repeated.
    pub fill: f32,
    /// The gap's fill taken this far past the rim, in pixels of the eye's picture.
    pub fill_margin_px: f32,
    /// The gap's fill blurred over places this far apart, in pixels of the eye's picture (0: not
    /// blurred).
    pub fill_blur_px: f32,
    /// Alternate-eye stereo is on (`stereo_alternate`): pictures the mod drew for one eye are
    /// shown as they are in that eye and moved the whole way for the other.
    pub alternate: bool,
    /// (0.5.12) Pure alternate eyes (`stereo_alternate_pure`): each eye shows its own newest
    /// picture as it is (the other eye's from `other`), nothing moved by depth.
    pub pure: bool,
    /// (0.5.18) `aim_eye`, slewed (-1 to 1): with a picture from between the eyes, the eye on
    /// this side (+ right) gets less of the parallax (none at 1) and the other more (twice).
    pub aim: f32,
    /// (0.5.117) `stereo_fill_wide`: the far side beside a gap is stretched over the gap, from this
    /// many widths of the gap (0: off, the fill above).
    pub fill_wide: f32,
    /// (0.5.117) `stereo_knee`: the part of `max_shift` over which the move comes to it softly
    /// (0: cut off at it).
    pub knee: f32,
    /// (0.5.116) `stereo_car_far`: the depths (1 at the near plane) from which and at which what
    /// is seen loses its move sideways ((0, 0): off).
    pub flat: (f32, f32),
    /// `stereo_held`: what is in the hands.
    pub held: Held,
    /// (0.5.116) `stereo_thin`: near things up to twice this many depth points across take the
    /// depth of what is behind them (0: off).
    pub thin: u32,
    /// (0.5.134) `stereo_posts`: a solid thin thing, as a post, keeps all its depth with `thin` (and `smooth`).
    pub posts: bool,
    /// (0.5.123) `stereo_smooth`: the moves sideways go over this many depth points from a near thing to
    /// what is behind it, and `thin` works by degrees (0: off; `Renderer::smooth_depth`).
    pub smooth: u32,
    /// (0.5.124) `stereo_steady`: how much of the last picture's smooth moves is kept (0: none).
    pub steady: f32,
    /// `stereo_steady_wide`: also where the view grew wider or narrower since the last picture (`turnwide.rs`).
    pub steady_wide: bool,
    /// (0.5.126) `stereo_whole`: nothing is bent, also with `smooth` 0; only the gap beside an edge is filled
    /// (0: off, 1: mirrored, 2: a band beside it stretched, 3: as `fill`, `fill_wide`... say; 4: mirrored, and
    /// the near thing's soft rim is taken off the background of the game's picture and put over the eye's).
    pub whole: u32,
    /// (0.5.118) `stereo_quick`: the same picture with fewer reads (`Renderer::quicken`).
    pub quick: bool,
    /// (0.5.19) PureDark AFW (`puredark`, with `pure`): the distance between the two cameras in
    /// metres (0: off).
    pub afw_baseline: f32,
    /// (0.5.99) The game blurs its picture now (its markers, its weapon wheel): what is near runs out
    /// past the edge its depth gives, which `own_other_eye` cuts along.
    pub blurred: bool,
}

impl Stereo {
    fn edges(&self) -> Edges {
        match self.whole {
            0 => Edges::Bent,
            4 => Edges::Matte,
            _ => Edges::Whole,
        }
    }

    /// How much of the last picture's moves is kept (`steady_moves`).
    fn kept(&self) -> f32 {
        if self.whole > 0 {
            WHOLE_KEPT
        } else {
            self.steady.clamp(0.0, STEADY_MOST)
        }
    }
}

pub(crate) struct Renderer {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    root: ID3D12RootSignature,
    vs: Vec<u8>,
    ps: Vec<u8>,
    ps_stereo: Vec<u8>,
    ps_ui: Vec<u8>,
    ps_remember: Vec<u8>,
    ps_thin: Vec<u8>,
    ps_shift: Vec<u8>,
    ps_block: Vec<u8>,
    ps_around: Vec<u8>,
    ps_quick: Vec<u8>,
    /// The shaders' text, for those made only once they are wanted (`smooth_code`).
    source: String,
    srv_heap: ID3D12DescriptorHeap,
    srv_size: usize,
    allocators: Vec<ID3D12CommandAllocator>,
    /// Per allocator: the card is done with its last list once the read fence reaches this.
    allocator_busy: [u64; ALLOCATORS],
    next_allocator: usize,
    list: ID3D12GraphicsCommandList,
    /// Signalled on `queue` after every draw.
    read_fence: ID3D12Fence,
    last_signalled: u64,
    event: HANDLE,
    /// Source textures of draws the card may not have finished.
    keep: Vec<(u64, ID3D12Resource)>,
    /// The one picture for both eyes (and the flat screen).
    targets: Option<Targets>,
    /// A picture for each eye (left, right).
    eyes: Option<[Targets; 2]>,
    /// The game's interface on a panel of its own.
    ui: Option<Targets>,
    /// (0.5.86) Rows its images have below the interface, for the markers' parts.
    ui_room: u32,
    /// (0.5.95) The markers seen around while they are open.
    memory: Option<Memory>,
    memory_failed: bool,
    /// (0.5.116) `stereo_thin`: two pictures of the depth's size the passes go between (the
    /// second holds the result), and that size.
    thin: Option<(Targets, (u32, u32))>,
    thin_failed: bool,
    /// (0.5.118) `stereo_quick`: what the eyes are made from, and their pipeline that reads it
    /// (made with the eyes' targets).
    quick: Option<Quick>,
    quick_pso: Option<ID3D12PipelineState>,
    quick_failed: bool,
    /// `marks_behind`: its shader (`None`: it did not compile) and the pipeline for the eyes' targets; the rings and
    /// wires of the next picture for two eyes, whether the last one has its own in it, and whether the log says so.
    ps_mark: Option<Vec<u8>>,
    mark_pso: Option<ID3D12PipelineState>,
    rings: Option<Pieces>,
    rings_in: bool,
    rings_told: bool,
    /// (0.5.123) `stereo_smooth`: made when it is first wanted, and its shaders (`ps_smooth`, `ps_block`,
    /// an eye's without and with `stereo_quick`).
    smooth: Option<Smooth>,
    smooth_code: [Option<[Vec<u8>; 4]>; 3],
    smooth_failed: bool,
    /// (0.5.124) `stereo_steady`: its shader, made when it is first wanted.
    steady_code: Option<Vec<u8>>,
    steady_failed: bool,
    /// (0.5.19) PureDark AFW, and the read fence's value after the last list it was recorded in
    /// (the plugin reuses its textures and descriptors: one list at a time on the card).
    afw: crate::afw::Afw,
    afw_busy: u64,
    /// (0.5.62) The other eye made by us (`own_other_eye`): one list at a time too (`afw_busy`).
    own: crate::othereye::OtherEye,
    /// The last stereo draw had its other eye made by PureDark.
    warped: bool,
    /// How much of the picture's light is taken (blink.rs).
    dim: f32,
    /// [`Self::set_sharpen`].
    sharp: f32,
    /// (0.5.67) The last made picture was `own_other_eye`'s, not PureDark's (for the log).
    own_made: bool,
    /// (0.5.117) `host_timing`: the card's clock in each list of draws; the list being recorded,
    /// and the slot of the one recorded last (until the card is given it).
    timer: crate::cardtime::Lazy,
    ticks: u64,
    /// (0.5.125) The draw being recorded is of a picture already shown (`draw_again`).
    again: bool,
    /// (0.5.131) `steady_first`, for the next draw.
    first: Option<Frame>,
    timing: Option<crate::cardtime::Running>,
    timed: Option<usize>,
    #[cfg(test)]
    last_timed: Option<usize>,
}

/// (0.5.118) `stereo_quick`: pictures worked out from each frame's depth.
struct Quick {
    /// The move sideways of each depth point (`ps_shift`); `stereo_smooth` has its own.
    shift: Option<Targets>,
    /// The most of it in each block of them (`ps_block`), and around each (`ps_around`).
    block: Targets,
    around: Targets,
    /// The depth's size they were made for.
    size: (u32, u32),
}

/// What the moves of `smooth_depth` are at an edge, and so which shaders read them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edges {
    /// `stereo_smooth`: no step.
    Bent = 0,
    /// `stereo_whole` 1 to 3: a step.
    Whole = 1,
    /// (0.5.130) `stereo_whole` 4: a step, and the near thing's soft rim is put over the background anew.
    Matte = 2,
}

/// (0.5.123) `stereo_smooth`: two pictures of the depth's size its passes go between (the second holds the
/// moves in the end), and the pipelines of what reads them.
struct Smooth {
    work: Targets,
    /// `ps_block` for these moves.
    block: ID3D12PipelineState,
    /// An eye without and with `stereo_quick`, for targets of `format`.
    eyes: [ID3D12PipelineState; 2],
    format: DXGI_FORMAT,
    size: (u32, u32),
    /// What they are for.
    edges: Edges,
    /// (0.5.124) `stereo_steady`: the moves of this picture and of the last, in turns (`ps_steady`).
    memory: Option<Targets>,
    /// What is in the memory's newest; `None`: nothing of use.
    last: Option<Remembered>,
    /// The eyes read the memory's (which has no jitter in it), not the moves just made.
    steadied: bool,
    /// Which of the memory's two: the newest, or the other, which then has those of a picture moved on by
    /// `move_between`. Those are only shown: the next real picture goes on from the last real one.
    shown: usize,
    /// Moved pictures were shown since the newest: real ones may be left out between.
    moved_since: bool,
    /// (0.5.133) With `stereo_whole`: what `both_sides` made last is of the moves in `shown`.
    sided: bool,
}

impl Smooth {
    /// The moves the eyes read.
    fn moves(&self) -> (&ID3D12Resource, DXGI_FORMAT) {
        match &self.memory {
            Some(m) if self.steadied && self.edges == Edges::Bent => {
                (&m.images[self.shown], STEADY_FORMAT)
            }
            _ => (
                &self.work.images[usize::from(self.edges == Edges::Bent)],
                SMOOTH_FORMAT,
            ),
        }
    }
}

/// (0.5.124) A picture's moves in the memory of `stereo_steady`, and what they were made with.
#[derive(Clone, Copy, Debug)]
struct Remembered {
    /// Which of the memory's two pictures.
    at: usize,
    /// `Depth::serial`.
    serial: u64,
    used: (u32, u32),
    made: std::time::Instant,
    k: f32,
    max_shift: f32,
    /// Where it bends and how: `knee`, `flat`, `held`, `thin`, `smooth`, `whole`, `posts`.
    shape: (f32, (f32, f32), Held, u32, u32, bool, bool),
    fov_deg: f32,
    aspect: f32,
    shift: [f32; 2],
    cam: Option<[f32; 16]>,
}

impl Remembered {
    fn of(at: usize, frame: &Frame, depth: &crate::depth::Depth, stereo: &Stereo) -> Self {
        Remembered {
            at,
            serial: depth.serial,
            used: depth.used,
            made: depth.made,
            k: stereo.k,
            max_shift: stereo.max_shift,
            shape: (
                stereo.knee,
                stereo.flat,
                stereo.held,
                stereo.thin,
                stereo.smooth,
                stereo.whole > 0,
                stereo.posts,
            ),
            fov_deg: frame.fov_deg,
            aspect: frame.aspect,
            shift: frame.shift,
            cam: frame.cam.map(|c| c.m),
        }
    }

    /// Made alike: the same settings and the same shape of the view.
    fn alike(&self, now: &Self) -> bool {
        self.alike_but(now, 1.0)
    }

    /// The same where a move is `grown` times as long now, as the view has another width: a move is a part of it.
    fn alike_but(&self, now: &Self, grown: f32) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() <= 0.01 * a.abs().max(b.abs());
        self.used == now.used
            && self.shape == now.shape
            && near(self.k * grown, now.k)
            && near(self.max_shift * grown, now.max_shift)
            && near(self.fov_deg, now.fov_deg)
            && near(self.aspect, now.aspect * grown)
            && (self.shift[0] - now.shift[0]).abs() < 0.002
            && (self.shift[1] - now.shift[1]).abs() < 0.002
    }

    /// Whether the picture of `now` is the next one after this one, from the same camera: its motion
    /// then says where everything was in this one. Then how many times as long this one's moves are in that one: 1,
    /// but with `wide` where the view changed its width between them (`turnwide.rs`; the motion tells that too).
    fn leads_to(&self, now: &Self, wide: bool) -> Option<f32> {
        // (Rows right, forward, up, place. A cut: over 5 m in one picture, or turned by over 30 degrees.)
        let cut = match (&self.cam, &now.cam) {
            (Some(a), Some(b)) => {
                let far: f32 = crate::cam::way(a, b).iter().map(|v| v * v).sum();
                let along: f32 = (4..7).map(|n| a[n] * b[n]).sum();
                far > 25.0 || along < 0.866
            }
            (None, None) => false,
            _ => true,
        };
        let grown = if wide && self.aspect > 0.1 && now.aspect > 0.1 {
            self.aspect / now.aspect
        } else {
            1.0
        };
        (now.serial == self.serial.wrapping_add(1)
            && now.made.saturating_duration_since(self.made) < STEADY_GAP
            && self.alike_but(now, grown)
            && !cut)
            .then_some(grown)
    }
}

/// (0.5.124) For the log: pictures whose moves `stereo_steady` joined to those before, and those it could not
/// (the first, one left out between, a cut, another view or setting).
pub(crate) static STEADIED: AtomicU64 = AtomicU64::new(0);
pub(crate) static STARTED_ANEW: AtomicU64 = AtomicU64::new(0);

/// Where the depth points of a picture really are (not a number: `depth.rs` gives 0).
fn jitter_of(depth: &crate::depth::Depth) -> [f32; 2] {
    depth.jitter.map(|j| j.clamp(-1.0, 1.0))
}

/// (0.5.95) The markers seen, by their direction in the world (`ps_remember`).
struct Memory {
    image: Targets,
    /// Where the camera was when it was last emptied; `None`: the markers are closed.
    place: Option<[f32; 3]>,
}

const MEMORY_SIZE: (u32, u32) = (4096, 1365);
const MEMORY_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
/// The directions are of no use from this far (m) from where they were seen.
const MEMORY_REACH: f32 = 4.0;

/// Descriptors per allocator: the picture, its depth, the other eye's last picture and its depth;
/// then the interface (four times: the table is four wide), PureDark's eye, and three tables of
/// `stereo_thin`'s passes; three of `stereo_quick`'s; one of `stereo_steady`'s, one of `stereo_whole`'s;
/// four more for the moves of a picture that is not shown itself (`steady_first`); and one of `marks_behind`'s.
const VIEWS: usize = 64;
/// (0.5.116) Where the tables of `stereo_thin` start: the game's depth; its first picture and the
/// game's depth; its second picture and the game's depth.
const THIN_TABLE: usize = 12;
const THIN_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;
/// (0.5.123) Half floats: a move of 12 pixels is right to about 0.01. Its passes use `stereo_thin`'s
/// tables, which then has none.
const SMOOTH_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
/// (0.5.124) `stereo_steady`: the moves just made, the game's depth, the last moves, the game's motion.
const STEADY_TABLE: usize = 36;
/// (0.5.126) `stereo_whole`: the moves `ps_smooth` looks around in.
const SIDES_TABLE: usize = 40;
const STEADY_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16_FLOAT;
/// (0.5.131) `steady_first`: what stands at `THIN_TABLE` and `STEADY_TABLE` for the picture shown.
const FIRST_THIN_TABLE: usize = 44;
const FIRST_STEADY_TABLE: usize = 56;
/// `marks_behind`: the game's depth, whatever the eyes read.
const MARK_TABLE: usize = 60;
/// The most of the last moves that can be kept.
pub(crate) const STEADY_MOST: f32 = 0.95;
/// (0.5.126) This much is kept with `stereo_whole`, which needs its edges still.
const WHOLE_KEPT: f32 = 0.92;
/// What is shown in a gap is read this far (pixels of the eye's picture) past the near thing's rim.
const WHOLE_MARGIN: f32 = 0.5;
/// The moves of two pictures are blended whole while they differ by less than this part of the largest move
/// (2 pixels of 12), and not at all from twice that.
const STEADY_LIMIT: f32 = 1.0 / 6.0;
/// The moves of a picture longer ago than this are of no use.
const STEADY_GAP: std::time::Duration = std::time::Duration::from_millis(250);
/// (0.5.125) Pictures from a real one to the next, late ones moved on by `move_between` between them.
const OVER_MOST: u64 = 4;
/// The most `stereo_smooth` can be (depth points).
pub(crate) const SMOOTH_MOST: u32 = 8;
/// (0.5.118) `stereo_quick`: what `ps_block` reads, what `ps_around` does, and what the eyes do.
const QUICK_TABLE: usize = 24;
const QUICK_EYES: usize = QUICK_TABLE + 2 * TABLE;
const AROUND_FORMAT: DXGI_FORMAT = DXGI_FORMAT_R32G32B32A32_FLOAT;
/// Depth points across and down a block of `ps_around` (`BLOCK` in the shader).
const BLOCK: u32 = 4;
/// `ps_around` is not worth it for moves over more depth points than this.
const REACH_MOST: f32 = 160.0;
/// The most `stereo_thin` can be (points to each side, in each pass).
pub(crate) const THIN_MOST: u32 = 8;
/// (0.5.20) Where the PureDark eye's own table starts (after the interface's).
const WARP_TABLE: usize = 8;
/// The table's width.
const TABLE: usize = 4;

/// How the interface is drawn on its panel (`ps_ui`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct UiLook {
    /// 0 premultiplied, 1 straight alpha, 2 inverted alpha.
    pub alpha: u32,
    pub brightness: f32,
    /// (0.5.16) Radius of the hole over the centre reticle, in heights of the picture (0: none).
    pub hide_center: f32,
    /// (0.5.106) A cutscene seen around the head: the game's cinema bars are left out.
    pub no_bars: bool,
    /// (0.5.86) The markers are open: their parts are drawn too, below (`math::markers_at`).
    pub markers: bool,
    /// (0.5.95) The camera the interface was drawn for, and the tangents of its view (to a side,
    /// up); None: not known, and the markers behind what is written are not shown.
    pub view: Option<(crate::cam::Cam, (f32, f32))>,
}

type SerializeRootSignature = unsafe extern "system" fn(
    *const D3D12_ROOT_SIGNATURE_DESC,
    i32,
    *mut *mut c_void,
    *mut *mut c_void,
) -> HRESULT;

fn blob_bytes(blob: &ID3DBlob) -> Vec<u8> {
    // SAFETY: the blob owns `GetBufferSize` bytes at `GetBufferPointer`.
    unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
            .to_vec()
    }
}

pub(crate) unsafe fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, String> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let r = D3DCompile(
        source.as_ptr().cast(),
        source.len(),
        s!("vivr_host"),
        None,
        None,
        entry,
        target,
        0,
        0,
        &mut code,
        Some(&mut errors),
    );
    match (r, code) {
        (Ok(()), Some(code)) => Ok(blob_bytes(&code)),
        (r, _) => {
            let text = errors
                .map(|e| String::from_utf8_lossy(&blob_bytes(&e)).into_owned())
                .unwrap_or_default();
            Err(format!(
                "the shader did not compile ({:?}): {}",
                r.err(),
                text.trim()
            ))
        }
    }
}

/// Makes the root signature `desc` describes.
pub(crate) unsafe fn serialize_root(
    device: &ID3D12Device,
    desc: &D3D12_ROOT_SIGNATURE_DESC,
) -> Result<ID3D12RootSignature, String> {
    // Resolved by hand: Darner loads d3d12.dll late and its own way, and this DLL must not pull
    // it in at load time through an import of its own.
    let module =
        GetModuleHandleW(w!("d3d12.dll")).map_err(|e| format!("d3d12.dll is not loaded: {e}"))?;
    let Some(f) = GetProcAddress(module, s!("D3D12SerializeRootSignature")) else {
        return Err("d3d12.dll has no D3D12SerializeRootSignature".into());
    };
    let serialize: SerializeRootSignature = std::mem::transmute(f);
    let mut blob: *mut c_void = std::ptr::null_mut();
    let mut errors: *mut c_void = std::ptr::null_mut();
    let hr = serialize(desc, D3D_ROOT_SIGNATURE_VERSION_1.0, &mut blob, &mut errors);
    if !errors.is_null() {
        drop(ID3DBlob::from_raw(errors));
    }
    if hr.is_err() || blob.is_null() {
        return Err(format!("D3D12SerializeRootSignature: {hr:?}"));
    }
    let blob = ID3DBlob::from_raw(blob);
    device
        .CreateRootSignature(0, &blob_bytes(&blob))
        .map_err(|e| format!("CreateRootSignature: {e}"))
}

/// The shaders, with the settings that go in as #defines.
fn shader_source(cfg: &crate::config::Config) -> String {
    format!(
        "#define EDGE_FADE {:.4}\n#define DEPTH_NEAREST {}\n#define FINE_FILTER {}\n#define RADAR_WIDE {:.4}\n#define RADAR_OVER {:.4}\n{SHADER}",
        cfg.edge_fade,
        u32::from(cfg.stereo_depth_nearest),
        u32::from(cfg.fine_filter),
        crate::math::RADAR_WIDE,
        crate::math::RADAR_OVER
    )
}

/// 32-bit values of the shaders' constants.
const CONSTANTS: usize = 44;
/// The last two of them: `dim` and `sharp`.
const DIM_AT: u32 = CONSTANTS as u32 - 2;
const SHARP_AT: u32 = CONSTANTS as u32 - 1;

unsafe fn root_signature(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
    // The game's picture (t0) and its depth (t1); this eye's own last picture (t2) and its depth (t3).
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: TABLE as u32,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: CONSTANTS as u32,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        BorderColor: D3D12_STATIC_BORDER_COLOR_OPAQUE_BLACK,
        MinLOD: 0.0,
        MaxLOD: 0.0,
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };
    serialize_root(device, &desc)
}

/// How a picture is used for one eye in alternate-eye stereo (`alt` in the shader).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Alt {
    /// From between the eyes: each eye moves it half the way (as without alternation).
    None,
    /// Drawn for this eye: shown as it is.
    Own,
    /// Drawn for the other eye: moved the whole way; the gaps from this eye's own last picture
    /// when there is one (its depth's used size).
    Other(Option<(u32, u32)>),
    /// (0.5.12, pure alternate eyes) This eye's own last picture (`other`, read as hsrc), shown
    /// as it is.
    OwnOld,
    /// (0.5.19) Made by PureDark from the other eye's frame (t2), without the side bars (this
    /// wide, in widths of the picture).
    Warped(f32, bool),
}

/// (0.5.117) `stereo_steps_auto`: the places along the row for a largest move of `max_shift`
/// (widths of the picture) over a depth `depth_width` points wide: one for each depth point the
/// move crosses, which reads every point there is, and never more than `steps`.
pub(crate) fn steps_for(max_shift: f32, depth_width: u32, steps: u32) -> u32 {
    let points = (max_shift.max(0.0) * depth_width as f32).ceil() as u32;
    points.clamp(8, steps.max(8))
}

/// Which eye (0 left, 1 right) a picture was drawn for, from the mod's stamp (1 left, 2 right).
pub(crate) fn drawn_for(eye: u8) -> Option<usize> {
    match eye {
        1 => Some(0),
        2 => Some(1),
        _ => None,
    }
}

/// How `frame` is used for eye `i` (0 left, 1 right), with `other` the newest picture drawn for
/// the other eye than `frame`'s.
pub(crate) fn alt_of(stereo: &Stereo, frame: &Frame, other: Option<&Frame>, i: usize) -> Alt {
    if !stereo.alternate {
        return Alt::None;
    }
    match drawn_for(frame.eye) {
        None => Alt::None,
        Some(e) if e == i => Alt::Own,
        Some(_)
            if stereo.pure
                && other.is_some_and(|o| {
                    drawn_for(o.eye) == Some(i)
                        && o.width == frame.width
                        && o.height == frame.height
                }) =>
        {
            Alt::OwnOld
        }
        Some(_) => Alt::Other(
            other
                .filter(|o| {
                    drawn_for(o.eye) == Some(i)
                        && o.width == frame.width
                        && o.height == frame.height
                })
                .and_then(|o| o.depth.as_ref().map(|d| d.used)),
        ),
    }
}

/// (0.5.18) While aiming (`aim_eye`) the aiming eye sees the game's picture unmoved, and in the
/// other everything moves twice as far.
fn aim_scale(stereo: &Stereo, eye: f32) -> f32 {
    (1.0 - stereo.aim.clamp(-1.0, 1.0) * eye.signum()).max(0.0)
}

/// (0.5.118) How far `ps_around` looks, in blocks of depth points: to the side the ray goes, as far as the
/// largest move of either eye; to the other, as far as `stereo_fill_wide` looks for a rim. None:
/// too far to be worth it.
fn quick_reach(stereo: &Stereo, used: u32) -> Option<(f32, f32)> {
    let scale = aim_scale(stereo, -1.0).max(aim_scale(stereo, 1.0));
    let across = used as f32 / (1.0 - 2.0 * stereo.bars.clamp(0.0, 0.2));
    let points = stereo.max_shift * scale * across;
    // One for the point each place falls in, one for the rounding; behind, two more for the last
    // place looked at.
    let ahead = points.ceil() + 2.0;
    let behind = (points * stereo.fill_wide.clamp(0.0, 4.0)).ceil() + 4.0;
    let blocks = |points: f32| (points / BLOCK as f32).ceil();
    (ahead <= REACH_MOST && behind <= REACH_MOST).then(|| (blocks(ahead), blocks(behind)))
}

/// The shader constants of one eye's picture (`eye`: -1 left, +1 right).
fn stereo_constants(
    frame: &Frame,
    target: DXGI_FORMAT,
    size: (u32, u32),
    stereo: &Stereo,
    eye: f32,
    alt: Alt,
) -> [u32; CONSTANTS] {
    let mut c = [0u32; CONSTANTS];
    c[0] = u32::from(is_linear_source(frame.format));
    c[1] = u32::from(is_srgb_target(target));
    // Drawn for the other eye: everything moves twice as far (the whole way between the eyes).
    let scale = match alt {
        Alt::Other(_) => 2.0,
        Alt::None => aim_scale(stereo, eye),
        _ => 1.0,
    };
    c[36] = scale.to_bits();
    match &frame.depth {
        Some(depth) if stereo.k > 0.0 && stereo.max_shift > 0.0 => {
            let steps = stereo.steps.clamp(4, 256);
            let max_shift = stereo.max_shift * scale;
            c[2] = u32::from(stereo.show_depth);
            c[3] = steps;
            c[4] = eye.to_bits();
            c[5] = (stereo.k * scale).to_bits();
            c[6] = max_shift.to_bits();
            c[32] = stereo.flat.0.to_bits();
            c[33] = stereo.flat.1.to_bits();
            for (at, v) in stereo.held.constants() {
                c[at] = v.to_bits();
            }
            c[34] = stereo.fill_wide.clamp(0.0, 4.0).to_bits();
            c[35] = stereo.knee.clamp(0.0, 1.0).to_bits();
            // Between two places looked at, a surface seen at a slant gets this much nearer at
            // most; more is the rim of something in front.
            c[7] = (2.0 * max_shift / steps as f32).to_bits();
            c[8] = (depth.used.0 as f32).to_bits();
            c[9] = (depth.used.1 as f32).to_bits();
            c[10] = (if stereo.inverted { 1.0f32 } else { 0.0 }).to_bits();
            c[11] = stereo.bars.clamp(0.0, 0.2).to_bits();
            // Pixels of the eye's picture as parts of its width (and, for the blur, its height).
            let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
            c[12] = stereo.fill.clamp(0.0, 1.0).to_bits();
            c[13] = (stereo.fill_margin_px.max(0.0) / w).to_bits();
            c[14] = (stereo.fill_blur_px.max(0.0) / w).to_bits();
            c[15] = (stereo.fill_blur_px.max(0.0) / h).to_bits();
            match alt {
                Alt::None => {}
                Alt::Own => c[16] = 1f32.to_bits(),
                Alt::OwnOld => c[16] = 3f32.to_bits(),
                Alt::Warped(..) => {}
                Alt::Other(hist) => {
                    c[16] = 2f32.to_bits();
                    if let Some((hw, hh)) = hist {
                        c[17] = 1f32.to_bits();
                        c[18] = (hw as f32).to_bits();
                        c[19] = (hh as f32).to_bits();
                    }
                }
            }
        }
        _ => {
            // No depth: nothing moves (t1 is the picture itself, read as far away everywhere).
            c[3] = 1;
            c[4] = eye.to_bits();
            c[5] = 0f32.to_bits();
            c[6] = 0.001f32.to_bits();
            c[7] = 1f32.to_bits();
            c[8] = 1f32.to_bits();
            c[9] = 1f32.to_bits();
            c[10] = 1f32.to_bits();
            c[12] = 1f32.to_bits();
        }
    }
    if let Alt::Warped(bars, own_old) = alt {
        c[16] = 4f32.to_bits();
        // (0.5.21) hist_used_x (18): the bar; hist_used_y (19): there is an own last picture.
        // (0.5.19/0.5.20 put them one place too early: 0.5.19 stretched the picture over the
        // bars, 0.5.20 drew black.)
        c[18] = bars.clamp(0.0, 0.2).to_bits();
        c[19] = (if own_old { 1f32 } else { 0.0 }).to_bits();
    }
    c
}

impl Renderer {
    /// A queue of its own on the game's device, and everything that does not depend on the
    /// headset's swapchain.
    pub(crate) unsafe fn new(device: &ID3D12Device) -> Result<Renderer, String> {
        let e = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let make = |priority: D3D12_COMMAND_QUEUE_PRIORITY| {
            device.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                Priority: priority.0,
                Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
                NodeMask: 0,
            })
        };
        // (0.5.116) `queue_high`: the game fills the card, and the headset's few draws (one for
        // each new picture) wait behind the game's; the headset loop then misses its frames. With
        // the high priority the card takes them first. If the device refuses it, as before.
        let queue = if crate::config::get().queue_high {
            match make(D3D12_COMMAND_QUEUE_PRIORITY_HIGH) {
                Ok(queue) => {
                    log!("headset: its queue has the card's high priority (queue_high)");
                    queue
                }
                Err(err) => {
                    log!("headset: queue_high: the device gave no high priority queue ({err}); the normal one is used");
                    make(D3D12_COMMAND_QUEUE_PRIORITY_NORMAL).map_err(e("CreateCommandQueue"))?
                }
            }
        } else {
            make(D3D12_COMMAND_QUEUE_PRIORITY_NORMAL).map_err(e("CreateCommandQueue"))?
        };
        if let Some(kind) = crate::config::get().reflex_queue {
            crate::oob::notify(&queue, kind);
        }
        let ticks = queue.GetTimestampFrequency().unwrap_or(0);
        let root = root_signature(device)?;
        // (0.5.17) The edge fade goes in as a #define (the shaders are made once a session).
        let cfg = crate::config::get();
        let source = shader_source(&cfg);
        let vs = compile(&source, s!("vs"), s!("vs_5_0"))?;
        let ps = compile(&source, s!("ps"), s!("ps_5_0"))?;
        let ps_stereo = compile(&source, s!("ps_stereo"), s!("ps_5_0"))?;
        let ps_ui = compile(&source, s!("ps_ui"), s!("ps_5_0"))?;
        let ps_remember = compile(&source, s!("ps_remember"), s!("ps_5_0"))?;
        let ps_thin = compile(&source, s!("ps_thin"), s!("ps_5_0"))?;
        let ps_shift = compile(&source, s!("ps_shift"), s!("ps_5_0"))?;
        let ps_block = compile(&source, s!("ps_block"), s!("ps_5_0"))?;
        let ps_around = compile(&source, s!("ps_around"), s!("ps_5_0"))?;
        let quick = format!("#define QUICK 1\n{source}");
        let ps_quick = compile(&quick, s!("ps_stereo"), s!("ps_5_0"))?;
        // (Nothing else needs it: without it the rings are a layer over the picture.)
        let mark = format!("#define MARK 1\n{source}");
        let ps_mark = match compile(&mark, s!("ps_mark"), s!("ps_5_0")) {
            Ok(code) => Some(code),
            Err(e) => {
                log!("headset: marks_behind is not used: {e}");
                None
            }
        };
        let srv_heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: (ALLOCATORS * VIEWS) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .map_err(e("CreateDescriptorHeap"))?;
        let srv_size = device
            .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
            as usize;
        let mut allocators = Vec::new();
        for _ in 0..ALLOCATORS {
            allocators.push(
                device
                    .CreateCommandAllocator::<ID3D12CommandAllocator>(
                        D3D12_COMMAND_LIST_TYPE_DIRECT,
                    )
                    .map_err(e("CreateCommandAllocator"))?,
            );
        }
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocators[0], None)
            .map_err(e("CreateCommandList"))?;
        list.Close().map_err(e("Close"))?;
        let read_fence: ID3D12Fence = device
            .CreateFence(0, D3D12_FENCE_FLAG_NONE)
            .map_err(e("CreateFence"))?;
        let event = CreateEventW(None, false, false, None).map_err(e("CreateEventW"))?;
        Ok(Renderer {
            device: device.clone(),
            queue,
            root,
            vs,
            ps,
            ps_stereo,
            ps_ui,
            ps_remember,
            ps_thin,
            ps_shift,
            ps_block,
            ps_around,
            ps_quick,
            source,
            srv_heap,
            srv_size,
            allocators,
            allocator_busy: [0; ALLOCATORS],
            next_allocator: 0,
            list,
            read_fence,
            last_signalled: 0,
            event,
            keep: Vec::new(),
            targets: None,
            eyes: None,
            ui: None,
            ui_room: 0,
            memory: None,
            memory_failed: false,
            thin: None,
            thin_failed: false,
            quick: None,
            quick_pso: None,
            quick_failed: false,
            ps_mark,
            mark_pso: None,
            rings: None,
            rings_in: false,
            rings_told: false,
            smooth: None,
            smooth_code: [None, None, None],
            smooth_failed: false,
            steady_code: None,
            steady_failed: false,
            afw: crate::afw::Afw::new(),
            afw_busy: 0,
            own: Default::default(),
            warped: false,
            dim: 0.0,
            sharp: cfg.sharpen,
            own_made: false,
            timer: Default::default(),
            ticks,
            again: false,
            first: None,
            timing: None,
            timed: None,
            #[cfg(test)]
            last_timed: None,
        })
    }

    pub(crate) fn queue(&self) -> &ID3D12CommandQueue {
        &self.queue
    }

    pub(crate) fn read_fence(&self) -> &ID3D12Fence {
        &self.read_fence
    }

    /// Views and a pipeline for the images of one headset swapchain (`raw`: `ID3D12Resource`
    /// pointers the runtime owns), drawn with the pixel shader `ps`.
    unsafe fn make_targets(
        &self,
        raw: &[*mut c_void],
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        ps: &[u8],
    ) -> Result<Targets, String> {
        let e = |what: &'static str| move |e: windows::core::Error| format!("{what}: {e}");
        let mut images = Vec::new();
        for p in raw {
            let Some(res) = ID3D12Resource::from_raw_borrowed(p) else {
                return Err("the runtime gave a null swapchain image".into());
            };
            images.push(res.clone());
        }
        let heap: ID3D12DescriptorHeap = self
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: images.len().max(1) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                NodeMask: 0,
            })
            .map_err(e("CreateDescriptorHeap (targets)"))?;
        let rtv_size = self
            .device
            .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)
            as usize;
        let start = heap.GetCPUDescriptorHandleForHeapStart();
        for (i, image) in images.iter().enumerate() {
            // The format is given: runtimes make their images typeless.
            let desc = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_RTV {
                        MipSlice: 0,
                        PlaneSlice: 0,
                    },
                },
            };
            self.device.CreateRenderTargetView(
                image,
                Some(&desc),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: start.ptr + i * rtv_size,
                },
            );
        }

        Ok(Targets {
            images,
            heap,
            rtv_size,
            format,
            width,
            height,
            pso: self.make_pso(format, ps)?,
        })
    }

    /// The pipeline of the pixel shader `ps` for targets of `format`.
    unsafe fn make_pso(
        &self,
        format: DXGI_FORMAT,
        ps: &[u8],
    ) -> Result<ID3D12PipelineState, String> {
        self.make_pso_as(format, ps, false)
    }

    /// `over`: what it draws goes over what is there, its light already times its cover.
    unsafe fn make_pso_as(
        &self,
        format: DXGI_FORMAT,
        ps: &[u8],
        over: bool,
    ) -> Result<ID3D12PipelineState, String> {
        let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: a copy of the pointer without a reference of its own, never dropped.
            pRootSignature: ManuallyDrop::new(std::mem::transmute_copy(&self.root)),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: self.vs.as_ptr().cast(),
                BytecodeLength: self.vs.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: ps.as_ptr().cast(),
                BytecodeLength: ps.len(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        pso_desc.BlendState.RenderTarget[0].RenderTargetWriteMask =
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
        if over {
            pso_desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                LogicOpEnable: false.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                // (The picture stays solid.)
                SrcBlendAlpha: D3D12_BLEND_ZERO,
                DestBlendAlpha: D3D12_BLEND_ONE,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
        }
        pso_desc.RTVFormats[0] = format;
        self.device
            .CreateGraphicsPipelineState(&pso_desc)
            .map_err(|e| format!("CreateGraphicsPipelineState: {e}"))
    }

    /// The headset swapchain's images for the one picture both eyes share.
    pub(crate) unsafe fn set_targets(
        &mut self,
        raw: &[*mut c_void],
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        self.clear_targets();
        self.targets = Some(self.make_targets(raw, format, width, height, &self.ps)?);
        Ok(())
    }

    /// The images of the two swapchains (left, right) of the stereo picture.
    pub(crate) unsafe fn set_eye_targets(
        &mut self,
        raw: [&[*mut c_void]; 2],
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        self.clear_eye_targets();
        let left = self.make_targets(raw[0], format, width, height, &self.ps_stereo)?;
        let right = self.make_targets(raw[1], format, width, height, &self.ps_stereo)?;
        self.quick_pso = match self.make_pso(format, &self.ps_quick) {
            Ok(pso) => Some(pso),
            Err(e) => {
                log!("headset: stereo_quick is not used: {e}");
                None
            }
        };
        self.mark_pso = self.ps_mark.as_ref().and_then(|ps| {
            self.make_pso_as(format, ps, true)
                .map_err(|e| log!("headset: marks_behind is not used: {e}"))
                .ok()
        });
        self.eyes = Some([left, right]);
        Ok(())
    }

    /// The images of the interface panel's swapchain.
    pub(crate) unsafe fn set_ui_targets(
        &mut self,
        raw: &[*mut c_void],
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        room: u32,
    ) -> Result<(), String> {
        self.clear_ui_targets();
        self.ui_room = room;
        self.ui = Some(self.make_targets(raw, format, width, height, &self.ps_ui)?);
        Ok(())
    }

    pub(crate) fn clear_ui_targets(&mut self) {
        if self.ui.is_some() {
            self.wait_idle(500);
            self.ui = None;
        }
    }

    /// Lets go of the headset swapchain's images (before that swapchain is destroyed).
    pub(crate) fn clear_targets(&mut self) {
        if self.targets.is_some() {
            self.wait_idle(500);
            self.targets = None;
        }
    }

    pub(crate) fn clear_eye_targets(&mut self) {
        if self.eyes.is_some() {
            self.wait_idle(500);
            self.eyes = None;
            self.quick_pso = None;
            self.mark_pso = None;
        }
    }

    fn completed(&self) -> u64 {
        // SAFETY: a plain call on a live fence.
        unsafe { self.read_fence.GetCompletedValue() }
    }

    /// A draw can be recorded now (an allocator the card has finished with is free).
    pub(crate) fn ready(&mut self) -> bool {
        let done = self.completed();
        self.keep.retain(|(value, _)| *value > done);
        (self.targets.is_some() || self.eyes.is_some())
            && self.allocator_busy[self.next_allocator] <= done
    }

    /// Draws `frame` into image `index` of the targets, after the present side's copy into it
    /// (`copy_fence` at the frame's value) is done on the card; `value`: what the read fence is
    /// signalled with afterwards, in every case (the present side waits for it before it writes
    /// that texture again).
    /// With `ui` (image index of the panel's swapchain, and how it looks), the frame's interface
    /// is drawn into the panel too, in the same list.
    pub(crate) unsafe fn draw(
        &mut self,
        index: usize,
        frame: &Frame,
        ui: Option<(usize, UiLook)>,
        copy_fence: &ID3D12Fence,
        value: u64,
    ) -> Result<(), String> {
        let recorded = self.record(index, frame).and_then(|()| {
            self.time_mark();
            self.record_ui(frame, ui)
        });
        let recorded = recorded.and_then(|()| {
            self.time_stop();
            self.list.Close()
        });
        self.submit(recorded, frame, copy_fence, value)
    }

    /// Draws `frame` as a picture for each eye into the images `indices` (left, right) of the eye
    /// targets, each eye seeing nearer things moved sideways by `stereo` and the frame's depth
    /// (without depth: the same picture for both). Fences as in `draw`.
    /// `other`: the newest picture drawn for the other eye than `frame`'s (alternate-eye stereo;
    /// its copy is done on the card, it is older than `frame`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) unsafe fn draw_stereo(
        &mut self,
        indices: [usize; 2],
        frame: &Frame,
        other: Option<&Frame>,
        stereo: &Stereo,
        ui: Option<(usize, UiLook)>,
        copy_fence: &ID3D12Fence,
        value: u64,
    ) -> Result<(), String> {
        let other = other.filter(|_| stereo.alternate);
        self.warped = false;
        let recorded = self
            .record_stereo(indices, frame, other, stereo)
            .and_then(|()| {
                self.time_mark();
                self.record_ui(frame, ui)
            });
        let recorded = recorded.and_then(|()| {
            self.time_stop();
            self.list.Close()
        });
        let result = self.submit(recorded, frame, copy_fence, value);
        if self.warped {
            // (Signalled in every case, so a failed submit cannot keep PureDark waiting.)
            self.afw_busy = value;
            if result.is_err() {
                self.warped = false;
            }
        }
        if result.is_ok() {
            if let Some(o) = other {
                self.keep.push((value, o.tex.clone()));
                if let Some(depth) = &o.depth {
                    self.keep.push((value, depth.tex.clone()));
                }
            }
        }
        result
    }

    /// (0.5.125) The card has finished everything drawn here.
    pub(crate) fn idle(&self) -> bool {
        self.completed() >= self.last_signalled
    }

    /// (0.5.125) `move_between`: `draw_stereo` for a picture already shown, without its interface.
    pub(crate) unsafe fn draw_again(
        &mut self,
        indices: [usize; 2],
        frame: &Frame,
        stereo: &Stereo,
        copy_fence: &ID3D12Fence,
        value: u64,
    ) -> Result<(), String> {
        self.again = true;
        let r = self.draw_stereo(indices, frame, None, stereo, None, copy_fence, value);
        self.again = false;
        r
    }

    /// (0.5.131) The next picture drawn for two eyes is `frame` moved on (`move_between`), and `frame` itself is not
    /// shown: with `stereo_steady` its moves are joined to those kept all the same, before. Else what is kept would be
    /// of a picture ever longer ago, and nothing would be held still once that is too long. The draw waits for the
    /// copy of `frame` as for its own.
    pub(crate) fn steady_first(&mut self, frame: &Frame) {
        self.first = Some(frame.clone());
    }

    /// (0.5.117) `host_timing`: the first reading of the card's clock, in the list `begin` opened.
    unsafe fn time_start(&mut self) {
        self.timed = None;
        self.timing = self
            .timer
            .get(
                &self.device,
                self.ticks,
                if self.again {
                    &crate::cardtime::EXTRAS
                } else {
                    &crate::cardtime::DRAWS
                },
                "the headset's draws",
            )
            .map(|t| t.start(&self.list));
    }

    /// A part of the list ends here: `stereo_smooth`, the rest before the eyes, then the eyes.
    unsafe fn time_mark(&mut self) {
        if let (Some(running), Some(t)) = (self.timing.as_mut(), self.timer.made_mut()) {
            t.mark(&self.list, running);
        }
    }

    /// The list ends here.
    unsafe fn time_stop(&mut self) {
        if let (Some(running), Some(t)) = (self.timing.take(), self.timer.made_mut()) {
            self.timed = Some(t.stop(&self.list, running));
        }
    }

    /// (For the offline checks.) What the last list took on the card, once it has run (ms): before
    /// the eyes, the eyes, the interface.
    #[cfg(test)]
    pub(crate) fn last_time(&self) -> Option<[f64; 3]> {
        // SAFETY: the buffer is mapped for as long as the timer lives.
        unsafe {
            self.timer
                .made()
                .zip(self.last_timed)
                .and_then(|(t, s)| t.of(s))
                .map(|[smooth, before, eyes, ui]| [smooth + before, eyes, ui])
        }
    }

    unsafe fn submit(
        &mut self,
        recorded: windows::core::Result<()>,
        frame: &Frame,
        copy_fence: &ID3D12Fence,
        value: u64,
    ) -> Result<(), String> {
        let timed = self.timed.take();
        let mut result = recorded.map_err(|e| format!("recording the draw: {e}"));
        if result.is_ok() {
            match self.list.cast::<ID3D12CommandList>() {
                Ok(list) => {
                    if let Err(e) = self.queue.Wait(copy_fence, frame.fence_value) {
                        result = Err(format!("ID3D12CommandQueue::Wait: {e}"));
                    } else {
                        self.queue.ExecuteCommandLists(&[Some(list)]);
                        if let (Some(slot), Some(t)) = (timed, self.timer.made_mut()) {
                            t.sent(slot);
                            #[cfg(test)]
                            {
                                self.last_timed = Some(slot);
                            }
                        }
                        self.allocator_busy[self.next_allocator] = value;
                        self.next_allocator = (self.next_allocator + 1) % ALLOCATORS;
                        self.keep.push((value, frame.tex.clone()));
                        if let Some(depth) = &frame.depth {
                            self.keep.push((value, depth.tex.clone()));
                            if let Some(motion) = &depth.motion {
                                self.keep.push((value, motion.clone()));
                            }
                        }
                        if let Some(ui) = &frame.ui {
                            self.keep.push((value, ui.tex.clone()));
                        }
                    }
                }
                Err(e) => result = Err(format!("the command list: {e}")),
            }
        }
        match self.queue.Signal(&self.read_fence, value) {
            Ok(()) => self.last_signalled = value,
            Err(e) => result = result.and(Err(format!("ID3D12CommandQueue::Signal: {e}"))),
        }
        result
    }

    /// Resets the list on the next allocator and puts the frame's picture (t0) and its depth
    /// (t1; without one, the picture again), and `other`'s picture (t2) and depth (t3; without
    /// them, the frame's again) into that allocator's first four descriptors.
    unsafe fn begin(
        &self,
        pso: &ID3D12PipelineState,
        frame: &Frame,
        other: Option<&Frame>,
    ) -> windows::core::Result<()> {
        let a = self.next_allocator;
        let allocator = &self.allocators[a];
        allocator.Reset()?;
        self.list.Reset(allocator, pso)?;
        let list = &self.list;

        let mut srv_cpu = self.srv_heap.GetCPUDescriptorHandleForHeapStart();
        srv_cpu.ptr += a * VIEWS * self.srv_size;
        let mut srv_gpu = self.srv_heap.GetGPUDescriptorHandleForHeapStart();
        srv_gpu.ptr += (a * VIEWS * self.srv_size) as u64;
        let view = |format: DXGI_FORMAT| srv_desc(format);
        self.device
            .CreateShaderResourceView(&frame.tex, Some(&view(frame.format)), srv_cpu);
        let second = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: srv_cpu.ptr + self.srv_size,
        };
        match &frame.depth {
            Some(depth) => self.device.CreateShaderResourceView(
                &depth.tex,
                Some(&view(DXGI_FORMAT_R32_FLOAT)),
                second,
            ),
            None => {
                self.device
                    .CreateShaderResourceView(&frame.tex, Some(&view(frame.format)), second)
            }
        }
        let third = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: srv_cpu.ptr + 2 * self.srv_size,
        };
        let fourth = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: srv_cpu.ptr + 3 * self.srv_size,
        };
        let hist = other.unwrap_or(frame);
        self.device
            .CreateShaderResourceView(&hist.tex, Some(&view(hist.format)), third);
        match (&hist.depth, &frame.depth) {
            (Some(depth), _) | (None, Some(depth)) => self.device.CreateShaderResourceView(
                &depth.tex,
                Some(&view(DXGI_FORMAT_R32_FLOAT)),
                fourth,
            ),
            (None, None) => {
                self.device
                    .CreateShaderResourceView(&frame.tex, Some(&view(frame.format)), fourth)
            }
        }
        list.SetGraphicsRootSignature(&self.root);
        list.SetDescriptorHeaps(&[Some(self.srv_heap.clone())]);
        list.SetGraphicsRootDescriptorTable(0, srv_gpu);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        Ok(())
    }

    /// One triangle over the whole of image `index` of `t`, with `constants`.
    unsafe fn fill(&self, t: &Targets, index: usize, constants: &[u32; CONSTANTS]) {
        let all = [0, 0, t.width as i32, t.height as i32];
        self.fill_part(t, index, constants, all);
    }

    /// How much of the light of what is drawn from now on is taken (0: none).
    pub(crate) fn set_dim(&mut self, dim: f32) {
        self.dim = dim;
    }

    /// `sharpen`, from the next picture on (it was made into the shaders at the start, run 53).
    pub(crate) fn set_sharpen(&mut self, sharp: f32) {
        self.sharp = sharp;
    }

    /// `marks_behind`: the rings of light and the wires of the next picture drawn for two eyes (`None`: it has none in
    /// it, and they are a layer over it). Given anew before each.
    pub(crate) fn set_rings(&mut self, rings: Option<Pieces>) {
        self.rings = rings;
    }

    /// The last picture drawn for two eyes has its rings in it.
    pub(crate) fn rings_in(&self) -> bool {
        self.rings_in
    }

    /// The rings and wires into the image `index` of an eye, which is drawn already. `eyes`: the constants it was
    /// drawn with.
    unsafe fn draw_rings(
        &self,
        t: &Targets,
        index: usize,
        (rings, pso): (&Pieces, &ID3D12PipelineState),
        depth: &crate::depth::Depth,
        eyes: &[u32; CONSTANTS],
    ) {
        let (near, tan, shift) = (rings.near, rings.tan, rings.shift);
        let size = (t.width, t.height);
        let largest = f32::from_bits(eyes[6]);
        let mut pso = Some(pso);
        for piece in rings.pieces.iter().flatten() {
            let Some(part) = piece.part(rings, size, largest) else {
                continue;
            };
            if let Some(pso) = pso.take() {
                self.list.SetPipelineState(pso);
                let a = self.next_allocator;
                let table = D3D12_GPU_DESCRIPTOR_HANDLE {
                    ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                        + ((a * VIEWS + MARK_TABLE) * self.srv_size) as u64,
                };
                self.list.SetGraphicsRootDescriptorTable(0, table);
            }
            let mut constants = *eyes;
            constants[0] = 0; // (Their colours are encoded ones.)
            let [jx, jy] = jitter_of(depth);
            let ([x, y, z], [to_x, to_y, to_z], cover) = (piece.at, piece.to, piece.cover);
            let floats = [
                (8, depth.used.0 as f32),
                (9, depth.used.1 as f32),
                (12, cover.by),
                (13, cover.lean),
                (14, cover.soft),
                (15, cover.least),
                (16, piece.fade),
                (17, to_x),
                (18, to_y),
                (19, to_z),
                (20, jx),
                (21, jy),
                (22, tan.0),
                (23, tan.1),
                (24, x),
                (25, y),
                (26, z),
                (27, piece.size),
                (28, piece.look as f32),
                (29, near),
                (30, shift[0]),
                (31, shift[1]),
            ];
            for (at, v) in floats {
                constants[at] = v.to_bits();
            }
            let all = [0, 0, t.width as i32, t.height as i32];
            self.fill_within(t, index, &constants, all, part);
        }
    }

    /// Only `at` of the image (pixels: left, top, width, height).
    unsafe fn fill_part(
        &self,
        t: &Targets,
        index: usize,
        constants: &[u32; CONSTANTS],
        at: [i32; 4],
    ) {
        self.fill_within(t, index, constants, at, at);
    }

    /// The triangle over `at` of the image, and of that only what lies in `part`.
    unsafe fn fill_within(
        &self,
        t: &Targets,
        index: usize,
        constants: &[u32; CONSTANTS],
        at: [i32; 4],
        part: [i32; 4],
    ) {
        let list = &self.list;
        let rtv = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: t.heap.GetCPUDescriptorHandleForHeapStart().ptr + index * t.rtv_size,
        };
        list.SetGraphicsRoot32BitConstants(1, CONSTANTS as u32, constants.as_ptr().cast(), 0);
        // (Only the eyes' shaders look at it.)
        list.SetGraphicsRoot32BitConstant(1, self.dim.to_bits(), DIM_AT);
        list.SetGraphicsRoot32BitConstant(1, self.sharp.to_bits(), SHARP_AT);
        list.RSSetViewports(&[D3D12_VIEWPORT {
            TopLeftX: at[0] as f32,
            TopLeftY: at[1] as f32,
            Width: at[2] as f32,
            Height: at[3] as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]);
        list.RSSetScissorRects(&[RECT {
            left: part[0],
            top: part[1],
            right: part[0] + part[2],
            bottom: part[1] + part[3],
        }]);
        // The image is handed over as a render target and goes back as one (XR_KHR_D3D12_enable).
        list.OMSetRenderTargets(1, Some(&rtv), false, None);
        list.DrawInstanced(3, 1, 0, 0);
    }

    unsafe fn record(&mut self, index: usize, frame: &Frame) -> windows::core::Result<()> {
        let Some(t) = self.targets.as_ref() else {
            return Err(windows::core::Error::empty());
        };
        if index >= t.images.len() {
            return Err(windows::core::Error::empty());
        }
        let (pso, format) = (t.pso.clone(), t.format);
        self.begin(&pso, frame, None)?;
        self.time_start();
        self.time_mark();
        self.time_mark();
        let Some(t) = self.targets.as_ref() else {
            return Err(windows::core::Error::empty());
        };
        let mut constants = [0u32; CONSTANTS];
        constants[0] = u32::from(is_linear_source(frame.format));
        constants[1] = u32::from(is_srgb_target(format));
        self.fill(t, index, &constants);
        Ok(())
    }

    /// Makes the markers' memory, empty.
    unsafe fn make_memory(&self) -> Result<Memory, String> {
        let (width, height) = MEMORY_SIZE;
        let mut tex: Option<ID3D12Resource> = None;
        self.device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Alignment: 0,
                    Width: u64::from(width),
                    Height: height,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: MEMORY_FORMAT,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                },
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                Some(&D3D12_CLEAR_VALUE {
                    Format: MEMORY_FORMAT,
                    Anonymous: D3D12_CLEAR_VALUE_0 { Color: [0.0; 4] },
                }),
                &mut tex,
            )
            .map_err(|e| format!("CreateCommittedResource: {e}"))?;
        let tex = tex.ok_or("CreateCommittedResource gave nothing")?;
        Ok(Memory {
            image: self.make_targets(
                &[tex.as_raw()],
                MEMORY_FORMAT,
                width,
                height,
                &self.ps_remember,
            )?,
            place: None,
        })
    }

    /// Whether the markers are remembered now, seen from `view`; and whether the memory is to be
    /// emptied first (just opened, or gone far).
    unsafe fn use_memory(&mut self, look: &UiLook) -> (bool, bool) {
        let seen = look
            .view
            .filter(|(c, t)| look.markers && c.sane() && t.0 > 0.1 && t.1 > 0.1);
        let Some((cam, _)) = seen else {
            if let Some(m) = self.memory.as_mut().filter(|_| !look.markers) {
                m.place = None;
            }
            return (false, false);
        };
        if self.memory.is_none() && !self.memory_failed {
            match self.make_memory() {
                Ok(m) => self.memory = Some(m),
                Err(e) => {
                    self.memory_failed = true;
                    log!("headset: the markers are not remembered: {e}");
                }
            }
        }
        let Some(m) = self.memory.as_mut() else {
            return (false, false);
        };
        let at = [cam.m[12], cam.m[13], cam.m[14]];
        let near = m
            .place
            .is_some_and(|p| crate::cuts::distance(p, at) < MEMORY_REACH);
        if !near {
            m.place = Some(at);
        }
        (true, !near)
    }

    /// The frame's interface into image `ui.0` of the panel's targets, in the open list (after
    /// `begin`, which put the views of the allocator in use in place).
    unsafe fn record_ui(
        &mut self,
        frame: &Frame,
        ui: Option<(usize, UiLook)>,
    ) -> windows::core::Result<()> {
        let (remember, empty) = match ui {
            Some((_, look)) if frame.ui.is_some() && self.ui_room > 0 => self.use_memory(&look),
            _ => (false, false),
        };
        let memory = self.memory.as_ref().filter(|_| remember);
        let (Some((index, look)), Some(src), Some(t)) = (ui, frame.ui.as_ref(), self.ui.as_ref())
        else {
            return Ok(());
        };
        if index >= t.images.len() {
            return Err(windows::core::Error::empty());
        }
        let a = self.next_allocator;
        let cpu = self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
            + (a * VIEWS + TABLE) * self.srv_size;
        let desc = srv_desc(src.format);
        let memory_desc = srv_desc(MEMORY_FORMAT);
        for k in 0..TABLE {
            // (0.5.95) The markers' memory is t2.
            let (tex, desc) = match memory {
                Some(m) if k == 2 => (&m.image.images[0], &memory_desc),
                _ => (&src.tex, &desc),
            };
            self.device.CreateShaderResourceView(
                tex,
                Some(desc),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: cpu + k * self.srv_size,
                },
            );
        }
        let gpu = self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
            + ((a * VIEWS + TABLE) * self.srv_size) as u64;
        self.list.SetPipelineState(&t.pso);
        self.list
            .SetGraphicsRootDescriptorTable(0, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu });
        let mut constants = [0u32; CONSTANTS];
        constants[0] = u32::from(is_linear_source(src.format));
        constants[1] = u32::from(is_srgb_target(t.format));
        constants[2] = look.alpha.min(2);
        // (1 to 3: the markers' parts, below.)
        constants[3] = if look.no_bars { 4 } else { 0 };
        constants[5] = look.brightness.clamp(0.2, 3.0).to_bits();
        constants[6] = look.hide_center.clamp(0.0, 0.2).to_bits();
        let own = [0, 0, t.width as i32, t.height as i32];
        self.fill_part(t, index, &constants, own);
        if self.ui_room == 0 {
            return Ok(());
        }
        // Below it: empty, or the markers' parts.
        let rtv = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: t.heap.GetCPUDescriptorHandleForHeapStart().ptr + index * t.rtv_size,
        };
        let below = RECT {
            left: 0,
            top: t.height as i32,
            right: t.width as i32,
            bottom: (t.height + self.ui_room) as i32,
        };
        self.list
            .ClearRenderTargetView(rtv, &[0.0; 4], Some(&[below]));
        if look.markers {
            let card = crate::math::card_part(src.shape);
            let rows = crate::math::markers_rows(src.shape);
            for (to, v) in constants[8..10].iter_mut().zip(rows) {
                *to = v.to_bits();
            }
            for (to, v) in constants[16..20].iter_mut().zip(card) {
                *to = v.to_bits();
            }
            let whole = crate::math::card_part(crate::math::UI_SHAPE);
            constants[12] = ((card[3] - card[1]) / (whole[3] - whole[1])).to_bits();
            if let (Some(m), Some((cam, tan))) = (memory, look.view) {
                let rows = [(0, tan.0), (4, tan.1), (8, 1.0)];
                for (to, (row, last)) in constants[20..32].chunks_exact_mut(4).zip(rows) {
                    let v = [cam.m[row], cam.m[row + 1], cam.m[row + 2], last];
                    for (to, v) in to.iter_mut().zip(v) {
                        *to = v.to_bits();
                    }
                }
                let tex = &m.image.images[0];
                let (read, write) = (
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                );
                self.list
                    .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
                if empty {
                    let all = m.image.heap.GetCPUDescriptorHandleForHeapStart();
                    self.list.ClearRenderTargetView(all, &[0.0; 4], None);
                }
                self.list.SetPipelineState(&m.image.pso);
                self.fill(&m.image, 0, &constants);
                self.list
                    .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
                self.list.SetPipelineState(&t.pso);
            }
            let parts = crate::math::markers_at(t.width, t.height, src.shape);
            for (n, at) in parts.into_iter().enumerate() {
                constants[3] = n as u32 + 1;
                self.fill_part(t, index, &constants, at);
            }
        }
        Ok(())
    }

    /// (0.5.116) The two pictures `stereo_thin` works in, of the depth's size.
    unsafe fn make_thin(&self, size: (u32, u32)) -> Result<Targets, String> {
        self.make_work(2, size, THIN_FORMAT, &self.ps_thin)
    }

    /// `count` pictures of our own to work in, drawn with the pixel shader `ps` and then read.
    unsafe fn make_work(
        &self,
        count: usize,
        size: (u32, u32),
        format: DXGI_FORMAT,
        ps: &[u8],
    ) -> Result<Targets, String> {
        let mut made = Vec::new();
        for _ in 0..count {
            let mut tex: Option<ID3D12Resource> = None;
            self.device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES {
                        Type: D3D12_HEAP_TYPE_DEFAULT,
                        ..Default::default()
                    },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Alignment: 0,
                        Width: u64::from(size.0),
                        Height: size.1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    },
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    Some(&D3D12_CLEAR_VALUE {
                        Format: format,
                        Anonymous: D3D12_CLEAR_VALUE_0 { Color: [0.0; 4] },
                    }),
                    &mut tex,
                )
                .map_err(|e| format!("CreateCommittedResource: {e}"))?;
            made.push(tex.ok_or("CreateCommittedResource gave nothing")?);
        }
        let raw: Vec<*mut c_void> = made.iter().map(|t: &ID3D12Resource| t.as_raw()).collect();
        self.make_targets(&raw, format, size.0, size.1, ps)
    }

    /// (0.5.123) The pictures and pipelines of `stereo_smooth`, for eyes of `format`. The shaders are made
    /// the first time.
    unsafe fn make_smooth(
        &mut self,
        size: (u32, u32),
        format: DXGI_FORMAT,
        edges: Edges,
    ) -> Result<Smooth, String> {
        if self.smooth_code[edges as usize].is_none() {
            let more = match edges {
                Edges::Bent => "",
                Edges::Whole => "#define WHOLE 1\n",
                Edges::Matte => "#define WHOLE 1\n#define MATTE 1\n",
            };
            let source = format!("{more}#define SMOOTH 1\n{}", self.source);
            let quick = format!("#define QUICK 1\n{source}");
            self.smooth_code[edges as usize] = Some([
                compile(&source, s!("ps_smooth"), s!("ps_5_0"))?,
                compile(&source, s!("ps_block"), s!("ps_5_0"))?,
                compile(&source, s!("ps_stereo"), s!("ps_5_0"))?,
                compile(&quick, s!("ps_stereo"), s!("ps_5_0"))?,
            ]);
        }
        let Some([passes, block, eye, eye_quick]) = self.smooth_code[edges as usize].as_ref()
        else {
            return Err("no shaders".into());
        };
        Ok(Smooth {
            work: self.make_work(2, size, SMOOTH_FORMAT, passes)?,
            block: self.make_pso(THIN_FORMAT, block)?,
            eyes: [
                self.make_pso(format, eye)?,
                self.make_pso(format, eye_quick)?,
            ],
            format,
            size,
            edges,
            memory: None,
            last: None,
            steadied: false,
            shown: 0,
            moved_since: false,
            sided: false,
        })
    }

    /// (0.5.124) The two pictures of `stereo_steady`, and its shader the first time.
    unsafe fn make_steady(&mut self, size: (u32, u32)) -> Result<Targets, String> {
        if self.steady_code.is_none() {
            let source = format!("#define STEADY 1\n#define SMOOTH 1\n{}", self.source);
            self.steady_code = Some(compile(&source, s!("ps_steady"), s!("ps_5_0"))?);
        }
        let code = self.steady_code.as_ref().ok_or("no shader")?;
        self.make_work(2, size, STEADY_FORMAT, code)
    }

    /// (0.5.124) `stereo_steady`, in the open list after `smooth_depth`'s passes: the moves they made joined to
    /// the last picture's, for the eyes to read instead. Without it (0, or the game gives no motion) the
    /// eyes read them as they are, and nothing is made.
    unsafe fn steady_moves(
        &mut self,
        frame: &Frame,
        depth: &crate::depth::Depth,
        stereo: &Stereo,
        mut constants: [u32; CONSTANTS],
        first: bool,
    ) {
        let table = if first {
            FIRST_STEADY_TABLE
        } else {
            STEADY_TABLE
        };
        let Some(s) = self.smooth.as_mut() else {
            return;
        };
        s.steadied = false;
        // (0.5.125) One moved on by `move_between`: its motion leads to the newest real one's place.
        let moved = crate::ahead::moved_from(depth.serial);
        let keep = stereo.kept();
        if moved.is_some()
            && (depth.motion.is_none() || keep <= 0.0 || s.memory.is_none() || s.last.is_none())
        {
            return;
        }
        let Some(motion) = depth.motion.as_ref().filter(|_| keep > 0.0) else {
            s.last = None;
            return;
        };
        if self.steady_failed {
            return;
        }
        let size = s.size;
        if s.memory.is_none() {
            match self.make_steady(size) {
                Ok(m) => {
                    log!("headset: stereo_steady: the moves of the last picture are kept");
                    if let Some(s) = self.smooth.as_mut() {
                        s.memory = Some(m);
                        s.last = None;
                    }
                }
                Err(e) => {
                    self.steady_failed = true;
                    log!("headset: stereo_steady is not used: {e}");
                    return;
                }
            }
        }
        let Some((s, m)) = self
            .smooth
            .as_ref()
            .and_then(|s| Some((s, s.memory.as_ref()?)))
        else {
            return;
        };
        let to = s.last.map_or(0, |l| 1 - l.at);
        let now = Remembered::of(to, frame, depth, stereo);
        // Pictures from the last real one to this: more than one only where a late one was moved on at once and so
        // never shown itself. Things are then taken to have gone on alike.
        let over = s.last.map_or(1, |l| match moved {
            Some(_) => 1,
            None if s.moved_since => depth.serial.wrapping_sub(l.serial).clamp(1, OVER_MOST),
            None => 1,
        });
        let grown = s.last.and_then(|l| {
            let now = Remembered {
                serial: moved.map_or(now.serial.wrapping_sub(over - 1), |to| to + 1),
                ..now
            };
            l.leads_to(&now, stereo.steady_wide)
        });
        let follows = grown.is_some();
        if moved.is_some() && !follows {
            return;
        }
        let a = self.next_allocator;
        let views = [
            (&s.work.images[1], SMOOTH_FORMAT),
            (&depth.tex, DXGI_FORMAT_R32_FLOAT),
            (&m.images[1 - to], STEADY_FORMAT),
            (motion, DXGI_FORMAT_R16G16_FLOAT),
        ];
        for (k, (tex, format)) in views.into_iter().enumerate() {
            self.device.CreateShaderResourceView(
                tex,
                Some(&srv_desc(format)),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                        + (a * VIEWS + table + k) * self.srv_size,
                },
            );
        }
        let [x, y] = jitter_of(depth);
        let floats = [
            (12, if follows { keep } else { 0.0 }),
            (13, f32::from(stereo.posts && stereo.whole == 0)),
            (20, x),
            (21, y),
            (22, size.0 as f32),
            (23, size.1 as f32),
            (24, depth.mv_scale[0] * over as f32),
            (25, depth.mv_scale[1] * over as f32),
            (26, stereo.max_shift * STEADY_LIMIT),
            (27, if stereo.whole > 0 { 1.0 } else { 0.0 }),
            (28, grown.unwrap_or(1.0)),
        ];
        // (With `stereo_whole` a step is kept where it is: only what is beside it counts.)
        constants[3] = if stereo.whole > 0 {
            1
        } else {
            stereo.smooth.min(SMOOTH_MOST)
        };
        for (at, v) in floats {
            constants[at] = v.to_bits();
        }
        let (read, write) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        self.list.SetPipelineState(&m.pso);
        self.list.SetGraphicsRootDescriptorTable(
            0,
            D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                    + ((a * VIEWS + table) * self.srv_size) as u64,
            },
        );
        let tex = &m.images[to];
        self.list
            .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
        let all = [0, 0, depth.used.0 as i32, depth.used.1 as i32];
        self.fill_part(m, to, &constants, all);
        self.list
            .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
        if moved.is_none() {
            let count = if follows { &STEADIED } else { &STARTED_ANEW };
            count.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(s) = self.smooth.as_mut() {
            if moved.is_none() {
                s.last = Some(now);
            }
            s.moved_since = moved.is_some();
            s.shown = to;
            s.steadied = true;
        }
    }

    /// (0.5.126) `stereo_whole`, in the open list after `steady_moves`: the moves to show and the most and the
    /// least of them around each point, into the picture the eyes then read.
    unsafe fn both_sides(&self, mut constants: [u32; CONSTANTS], all: [i32; 4]) {
        let Some(s) = self.smooth.as_ref() else {
            return;
        };
        // (The moves just made are in the second picture, the kept ones in the memory.)
        let from = match &s.memory {
            Some(m) if s.steadied => (&m.images[s.shown], STEADY_FORMAT),
            _ => (&s.work.images[1], SMOOTH_FORMAT),
        };
        let a = self.next_allocator * VIEWS + SIDES_TABLE;
        let heap = self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr;
        for k in 0..TABLE {
            self.device.CreateShaderResourceView(
                from.0,
                Some(&srv_desc(from.1)),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: heap + (a + k) * self.srv_size,
                },
            );
        }
        let (read, write) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        constants[2] = 9;
        constants[22] = (s.size.0 as f32).to_bits();
        constants[23] = (s.size.1 as f32).to_bits();
        self.list.SetPipelineState(&s.work.pso);
        self.list.SetGraphicsRootDescriptorTable(
            0,
            D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                    + (a * self.srv_size) as u64,
            },
        );
        let tex = &s.work.images[0];
        self.list
            .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
        self.fill_part(&s.work, 0, &constants, all);
        self.list
            .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
    }

    /// (0.5.123) `stereo_smooth`, in the open list after `begin`, instead of `thin_depth`: the moves
    /// sideways of the frame's depth with no step in them (`ps_smooth`), which the eyes then read (t1)
    /// with their own pipelines. Returns whether they do; without it all is as before. Not with
    /// alternate eyes, and nothing at all where nothing moves. `first`: only to keep them (`steady_first`).
    unsafe fn smooth_depth(&mut self, frame: &Frame, stereo: &Stereo, first: bool) -> bool {
        let wanted = (stereo.smooth > 0 || stereo.whole > 0)
            && !stereo.alternate
            && !stereo.pure
            && stereo.k > 0.0
            && stereo.max_shift > 0.0;
        let Some(depth) = frame.depth.as_ref().filter(|_| wanted) else {
            return false;
        };
        let Some(format) = self.eyes.as_ref().map(|e| e[0].format) else {
            return false;
        };
        let size = depth.size;
        if self.smooth_failed || size.0 == 0 || size.1 == 0 {
            return false;
        }
        if self
            .smooth
            .as_ref()
            .is_none_or(|s| (s.size, s.format, s.edges) != (size, format, stereo.edges()))
        {
            // Another size (seldom): the card finishes with the old pictures first.
            if self.smooth.is_some() && !self.wait_idle(500) {
                return false;
            }
            self.smooth = None;
            match self.make_smooth(size, format, stereo.edges()) {
                Ok(s) => {
                    log!(
                        "headset: {}: moves of {}x{} depth points",
                        if stereo.whole > 0 {
                            "stereo_whole: nothing beside an edge is bent"
                        } else {
                            "stereo_smooth: no steps"
                        },
                        size.0,
                        size.1
                    );
                    self.smooth = Some(s);
                }
                Err(e) => {
                    self.smooth_failed = true;
                    log!("headset: stereo_smooth and stereo_whole are not used: {e}");
                    return false;
                }
            }
        }
        let Some(s) = self.smooth.as_mut() else {
            return false;
        };
        // (0.5.124) The same picture once more: the moves kept of it are the ones it was shown with.
        let same = s.last.filter(|l| {
            s.memory.is_some()
                && stereo.kept() > 0.0
                && l.serial == depth.serial
                && l.alike(&Remembered::of(0, frame, depth, stereo))
        });
        // (0.5.133) Also where it was shown moved on since then, which has its moves in the other of the two. That was
        // taken for a new picture that nothing leads to, as none leads to itself: the memory began anew with each
        // picture that was shown moved and then as the game drew it.
        let as_shown =
            same.is_some_and(|l| s.steadied && l.at == s.shown && (s.sided || stereo.whole == 0));
        s.sided &= as_shown;
        if let Some(l) = same {
            (s.shown, s.steadied) = (l.at, true);
        }
        let Some(s) = self.smooth.as_ref() else {
            return false;
        };
        let a = self.next_allocator;
        let cpu = |k: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (a * VIEWS + k) * self.srv_size,
        };
        let gpu = |k: usize| D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + ((a * VIEWS + k) * self.srv_size) as u64,
        };
        // (What is around each point is still to be made of them, with `stereo_whole`: below.)
        if same.is_some() && (as_shown || stereo.whole == 0 || first) {
            let (tex, format) = s.moves();
            self.device
                .CreateShaderResourceView(tex, Some(&srv_desc(format)), cpu(1));
            return true;
        }
        // Three tables as `thin_depth`'s: what a pass reads (t0; the rest to have them filled) and the
        // game's depth (t1).
        let table = if first { FIRST_THIN_TABLE } else { THIN_TABLE };
        let own = (&depth.tex, DXGI_FORMAT_R32_FLOAT);
        let firsts = [
            own,
            (&s.work.images[0], SMOOTH_FORMAT),
            (&s.work.images[1], SMOOTH_FORMAT),
        ];
        for (n, first) in firsts.into_iter().enumerate() {
            for k in 0..TABLE {
                let (tex, format) = if k == 1 { own } else { first };
                self.device.CreateShaderResourceView(
                    tex,
                    Some(&srv_desc(format)),
                    cpu(table + n * TABLE + k),
                );
            }
        }
        let mut constants = [0u32; CONSTANTS];
        let floats = [
            (5, stereo.k),
            (6, stereo.max_shift),
            (8, depth.used.0 as f32),
            (9, depth.used.1 as f32),
            (10, if stereo.inverted { 1.0 } else { 0.0 }),
            (32, stereo.flat.0),
            (33, stereo.flat.1),
            (13, f32::from(stereo.posts)),
            (35, stereo.knee.clamp(0.0, 1.0)),
        ];
        for (at, v) in floats.into_iter().chain(stereo.held.constants()) {
            constants[at] = v.to_bits();
        }
        let at = [0, 0, depth.used.0 as i32, depth.used.1 as i32];
        if same.is_some() {
            self.both_sides(constants, at);
            let (tex, format) = s.moves();
            self.device
                .CreateShaderResourceView(tex, Some(&srv_desc(format)), cpu(1));
            if let Some(s) = self.smooth.as_mut() {
                s.sided = true;
            }
            return true;
        }
        let (read, write) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        self.list.SetPipelineState(&s.work.pso);
        let (thin, wide) = (stereo.thin.min(THIN_MOST), stereo.smooth.min(SMOOTH_MOST));
        // (what it reads, what it writes, which pass, points). The last one always writes the second.
        let thinned = [
            (0, 0, 0, thin),
            (1, 1, 1, thin),
            (2, 0, 2, thin),
            (1, 1, 3, thin),
        ];
        let plain = [(0, 1, 4, 0)];
        let firsts = if thin > 0 { &thinned[..] } else { &plain[..] };
        let lasts = [
            (2, 0, 5, wide),
            (1, 1, 6, wide),
            (2, 0, 7, wide),
            (1, 1, 8, wide),
        ];
        let lasts = if stereo.whole > 0 {
            &[][..]
        } else {
            &lasts[..]
        };
        for &(from, to, what, points) in firsts.iter().chain(lasts) {
            constants[2] = what;
            constants[3] = points;
            let tex = &s.work.images[to];
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
            self.list
                .SetGraphicsRootDescriptorTable(0, gpu(table + from * TABLE));
            self.fill_part(&s.work, to, &constants, at);
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
        }
        self.steady_moves(frame, depth, stereo, constants, first);
        if first {
            return true;
        }
        if stereo.whole > 0 {
            self.both_sides(constants, at);
            if let Some(s) = self.smooth.as_mut() {
                s.sided = true;
            }
        }
        // What the eyes read instead of the depth.
        let Some((tex, format)) = self.smooth.as_ref().map(Smooth::moves) else {
            return false;
        };
        self.device.CreateShaderResourceView(
            tex,
            Some(&srv_desc(format)),
            D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                    + (a * VIEWS + 1) * self.srv_size,
            },
        );
        true
    }

    /// (0.5.118) `stereo_quick`, in the open list after `begin` and `thin_depth`: the move sideways
    /// of each point of the depth the eyes would read (t1), and the most of it around each block of
    /// points, into the table at `QUICK_EYES`. Returns whether the eyes can be drawn from
    /// them (`quick_pso`); if not they are drawn as before. `smooth`: with the moves of `smooth_depth`.
    unsafe fn quicken(&mut self, frame: &Frame, stereo: &Stereo, smooth: bool) -> bool {
        let Some(depth) = frame.depth.as_ref() else {
            return false;
        };
        let size = depth.size;
        let wanted = stereo.quick && !stereo.alternate && stereo.k > 0.0 && stereo.max_shift > 0.0;
        if !wanted || self.quick_failed || self.quick_pso.is_none() || size.0 == 0 || size.1 == 0 {
            return false;
        }
        let Some((ahead, behind)) = quick_reach(stereo, depth.used.0) else {
            return false;
        };
        if self
            .quick
            .as_ref()
            .is_none_or(|q| q.size != size || (!smooth && q.shift.is_none()))
        {
            // Another size (seldom): the card finishes with the old pictures first.
            if self.quick.is_some() && !self.wait_idle(500) {
                return false;
            }
            self.quick = None;
            let blocks = (size.0.div_ceil(BLOCK), size.1.div_ceil(BLOCK));
            let made = (|| {
                Ok::<Quick, String>(Quick {
                    shift: if smooth {
                        None
                    } else {
                        Some(self.make_work(1, size, THIN_FORMAT, &self.ps_shift)?)
                    },
                    block: self.make_work(1, blocks, THIN_FORMAT, &self.ps_block)?,
                    around: self.make_work(1, blocks, AROUND_FORMAT, &self.ps_around)?,
                    size,
                })
            })();
            match made {
                Ok(q) => {
                    log!("headset: stereo_quick: the eyes are made with fewer reads");
                    self.quick = Some(q);
                }
                Err(e) => {
                    self.quick_failed = true;
                    log!("headset: stereo_quick is not used: {e}");
                    return false;
                }
            }
        }
        let Some(q) = self.quick.as_ref() else {
            return false;
        };
        let a = self.next_allocator;
        let base = self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr;
        let gpu = |k: usize| D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + ((a * VIEWS + k) * self.srv_size) as u64,
        };
        let own = q.shift.as_ref().filter(|_| !smooth);
        let given = self.smooth.as_ref().filter(|_| smooth);
        let moves = match (own, given) {
            (Some(t), _) => (&t.images[0], THIN_FORMAT),
            (None, Some(s)) => s.moves(),
            _ => return false,
        };
        let block = (&q.block.images[0], THIN_FORMAT);
        let around = (&q.around.images[0], AROUND_FORMAT);
        let picture = (&frame.tex, frame.format);
        // (The passes read t0 only; the rest of their tables are there to be filled.)
        let views = [
            moves, moves, moves, moves, block, block, block, block, picture, moves, around, around,
        ];
        for (k, (tex, format)) in views.into_iter().enumerate() {
            self.device.CreateShaderResourceView(
                tex,
                Some(&srv_desc(format)),
                D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: base + (a * VIEWS + QUICK_TABLE + k) * self.srv_size,
                },
            );
        }
        let mut constants = [0u32; CONSTANTS];
        let floats = [
            (5, stereo.k),
            (6, stereo.max_shift),
            (8, depth.used.0 as f32),
            (9, depth.used.1 as f32),
            (10, if stereo.inverted { 1.0 } else { 0.0 }),
            (32, stereo.flat.0),
            (33, stereo.flat.1),
            (35, stereo.knee.clamp(0.0, 1.0)),
            (37, ahead),
            (38, behind),
        ];
        for (at, v) in floats.into_iter().chain(stereo.held.constants()) {
            constants[at] = v.to_bits();
        }
        let blocks = (depth.used.0.div_ceil(BLOCK), depth.used.1.div_ceil(BLOCK));
        let (read, write) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let block_pso = given.map_or(&q.block.pso, |s| &s.block);
        let passes = [
            own.map(|t| (t, &t.pso, 0, depth.used)),
            Some((&q.block, block_pso, QUICK_TABLE, blocks)),
            Some((&q.around, &q.around.pso, QUICK_TABLE + TABLE, blocks)),
        ];
        for (t, pso, table, of) in passes.into_iter().flatten() {
            let tex = &t.images[0];
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
            self.list.SetPipelineState(pso);
            self.list.SetGraphicsRootDescriptorTable(0, gpu(table));
            self.fill_part(t, 0, &constants, [0, 0, of.0 as i32, of.1 as i32]);
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
        }
        true
    }

    /// (0.5.116) `stereo_thin`, in the open list after `begin`: the frame's depth without what is
    /// near and narrower than twice `reach` of its points (`ps_thin`), which the eyes then read as
    /// their depth (t1). Returns whether they do; without it they read the game's, as before.
    unsafe fn thin_depth(&mut self, frame: &Frame, reach: u32, inverted: bool) -> bool {
        let Some(depth) = frame.depth.as_ref().filter(|_| reach > 0) else {
            return false;
        };
        let size = depth.size;
        if size.0 == 0 || size.1 == 0 || self.thin_failed {
            return false;
        }
        if self.thin.as_ref().is_none_or(|(_, s)| *s != size) {
            // Another size (seldom): the card finishes with the old pictures first.
            if self.thin.is_some() && !self.wait_idle(500) {
                return false;
            }
            self.thin = None;
            match self.make_thin(size) {
                Ok(t) => {
                    log!(
                        "headset: stereo_thin: depth of {}x{} without thin near things",
                        size.0,
                        size.1
                    );
                    self.thin = Some((t, size));
                }
                Err(e) => {
                    self.thin_failed = true;
                    log!("headset: stereo_thin is not used: {e}");
                    return false;
                }
            }
        }
        let Some((t, _)) = self.thin.as_ref() else {
            return false;
        };
        let a = self.next_allocator;
        let cpu = |k: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (a * VIEWS + k) * self.srv_size,
        };
        let gpu = |k: usize| D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + ((a * VIEWS + k) * self.srv_size) as u64,
        };
        let view = srv_desc(THIN_FORMAT);
        // Three tables: what a pass reads (t0, and t2 and t3 to have them filled) and the game's
        // depth (t1).
        let firsts = [&depth.tex, &t.images[0], &t.images[1]];
        for (n, first) in firsts.into_iter().enumerate() {
            for k in 0..TABLE {
                let tex = if k == 1 { &depth.tex } else { first };
                self.device.CreateShaderResourceView(
                    tex,
                    Some(&view),
                    cpu(THIN_TABLE + n * TABLE + k),
                );
            }
        }
        let mut constants = [0u32; CONSTANTS];
        constants[3] = reach.min(THIN_MOST);
        constants[8] = (depth.used.0 as f32).to_bits();
        constants[9] = (depth.used.1 as f32).to_bits();
        constants[10] = (if inverted { 1.0f32 } else { 0.0 }).to_bits();
        let at = [0, 0, depth.used.0 as i32, depth.used.1 as i32];
        let (read, write) = (
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        self.list.SetPipelineState(&t.pso);
        // (what it reads, what it writes, down, which of the three it does)
        let passes = [(0, 0, 0, 0), (1, 1, 1, 0), (2, 0, 0, 1), (1, 1, 1, 2)];
        for (from, to, down, what) in passes {
            constants[0] = down;
            constants[2] = what;
            let tex = &t.images[to];
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, read, write)]);
            self.list
                .SetGraphicsRootDescriptorTable(0, gpu(THIN_TABLE + from * TABLE));
            self.fill_part(t, to, &constants, at);
            self.list
                .ResourceBarrier(&[crate::capture::transition(tex, write, read)]);
        }
        // The eyes' depth is the result.
        self.device
            .CreateShaderResourceView(&t.images[1], Some(&view), cpu(1));
        true
    }

    unsafe fn record_stereo(
        &mut self,
        indices: [usize; 2],
        frame: &Frame,
        other: Option<&Frame>,
        stereo: &Stereo,
    ) -> windows::core::Result<()> {
        self.rings_in = false;
        // (Alternate eyes show pictures of their own, each with its own pose: a layer as before.)
        let rings = self.rings.take().filter(|_| !stereo.alternate);
        let Some(eyes) = self.eyes.as_ref() else {
            return Err(windows::core::Error::empty());
        };
        if indices[0] >= eyes[0].images.len() || indices[1] >= eyes[1].images.len() {
            return Err(windows::core::Error::empty());
        }
        self.begin(&eyes[0].pso, frame, other)?;
        self.time_start();
        if let Some(first) = self.first.take().filter(|_| stereo.kept() > 0.0) {
            self.smooth_depth(&first, stereo, true);
        }
        let smooth = self.smooth_depth(frame, stereo, false);
        self.time_mark();
        // (With smooth moves there is no gap to stretch the far side over.)
        let stereo = &Stereo {
            fill_wide: if smooth && stereo.whole != 3 {
                0.0
            } else {
                stereo.fill_wide
            },
            ..*stereo
        };
        // (0.5.126) `stereo_whole`: the gap mirrored, or (0.5.128) a band beside it as wide as the gap stretched
        // over both, or as the settings of the fill say. (0.5.130) 4 fills it in the shader (`behind`).
        let stereo = &if smooth && matches!(stereo.whole, 1 | 2 | 4) {
            let mirrored = stereo.whole != 2;
            Stereo {
                fill: 1.0,
                fill_wide: if mirrored { 0.0 } else { 1.0 },
                fill_margin_px: WHOLE_MARGIN,
                fill_blur_px: 0.0,
                ..*stereo
            }
        } else {
            *stereo
        };
        let warped = self.warp(frame, other, stereo);
        if !smooth && !stereo.pure && stereo.k > 0.0 && stereo.max_shift > 0.0 {
            self.thin_depth(frame, stereo.thin, stereo.inverted);
        }
        let quick = self.quicken(frame, stereo, smooth);
        self.time_mark();
        let Some(eyes) = self.eyes.as_ref() else {
            return Err(windows::core::Error::empty());
        };
        let a = self.next_allocator;
        let table = |k: usize| D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.srv_heap.GetGPUDescriptorHandleForHeapStart().ptr
                + ((a * VIEWS + k) * self.srv_size) as u64,
        };
        let rings = match (&rings, &self.mark_pso, &frame.depth) {
            (Some(r), Some(pso), Some(depth)) => Some(((r, pso), depth)),
            _ => None,
        };
        if let Some((_, depth)) = rings {
            for n in 0..TABLE {
                let to = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                        + (a * VIEWS + MARK_TABLE + n) * self.srv_size,
                };
                let view = srv_desc(DXGI_FORMAT_R32_FLOAT);
                self.device
                    .CreateShaderResourceView(&depth.tex, Some(&view), to);
            }
        }
        for (i, t) in eyes.iter().enumerate() {
            let smooth = self.smooth.as_ref().filter(|_| smooth);
            let (pso, own_table) = match (&self.quick_pso, smooth) {
                (_, Some(s)) if quick => (&s.eyes[1], QUICK_EYES),
                (_, Some(s)) => (&s.eyes[0], 0),
                (Some(pso), None) if quick => (pso, QUICK_EYES),
                _ => (&t.pso, 0),
            };
            self.list.SetPipelineState(pso);
            let alt = match &warped {
                Some((e, w, own_old)) if *e != i => {
                    // (0.5.20) Its own table: t0 its last real picture, t1 the plugin's coverage.
                    self.list
                        .SetGraphicsRootDescriptorTable(0, table(WARP_TABLE));
                    Alt::Warped(w.bars, *own_old)
                }
                _ => {
                    self.list
                        .SetGraphicsRootDescriptorTable(0, table(own_table));
                    alt_of(stereo, frame, other, i)
                }
            };
            let mut constants = stereo_constants(
                frame,
                t.format,
                (t.width, t.height),
                stereo,
                if i == 0 { -1.0 } else { 1.0 },
                alt,
            );
            if let (Some(s), Some(depth)) = (smooth, &frame.depth) {
                // Where a depth point really is, in points (steadied moves have no jitter).
                let [x, y] = if s.steadied {
                    [0.0; 2]
                } else {
                    jitter_of(depth)
                };
                // (`cam_forward.z`: a step of so much is one, for `stereo_whole`: 2 pixels.)
                let step = 2.0 / frame.width.max(1) as f32;
                let floats = [x, y, s.size.0 as f32, s.size.1 as f32, 0.0, 0.0, step];
                for (to, v) in constants[20..27].iter_mut().zip(floats) {
                    *to = v.to_bits();
                }
            }
            self.fill(t, indices[i], &constants);
            if let Some((rings, depth)) = rings {
                self.draw_rings(t, indices[i], rings, depth, &constants);
            }
        }
        self.rings_in = rings.is_some();
        let any = rings.is_some_and(|((r, _), _)| r.pieces.iter().any(Option::is_some));
        if any && !self.rings_told {
            self.rings_told = true;
            log!("headset: the rings and the wires are in the eyes' pictures, and what is nearer covers them (marks_behind)");
        }
        Ok(())
    }

    /// (0.5.19) The last stereo draw's other eye was made by PureDark.
    pub(crate) fn warped(&self) -> bool {
        self.warped
    }

    /// (0.5.67) Who made the last picture of the other eye.
    pub(crate) fn maker(&self) -> &'static str {
        if self.own_made {
            "own_other_eye"
        } else {
            "puredark"
        }
    }

    /// (0.5.19) PureDark AFW, in the open list after `begin`: the eye `frame` was not drawn for
    /// gets the plugin's picture as t2 (the views and state `begin` set are put back after the
    /// plugin's passes). None: not used for this frame.
    unsafe fn warp(
        &mut self,
        frame: &Frame,
        other: Option<&Frame>,
        stereo: &Stereo,
    ) -> Option<(usize, crate::afw::Warped, bool)> {
        let cfg = crate::config::get();
        if !cfg.own_other_eye && self.completed() >= self.afw_busy {
            self.own.rest();
        }
        if !(stereo.pure && stereo.afw_baseline > 0.0) {
            return None;
        }
        let e = drawn_for(frame.eye)?;
        // One list with the plugin's work on the card at a time (a short wait, else not now).
        if !self.wait_for(self.afw_busy, 20) {
            crate::afw::REFUSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
        let mut warped = None;
        // (0.5.99) In a blurred picture the plugin goes first, and ours only without it. (0.5.101) It
        // makes the first one too: it stands still for 0.7 s when it starts, seen in the middle of a
        // game otherwise.
        let plugin_first =
            cfg.own_other_eye && cfg.puredark && (stereo.blurred || !self.afw.at_work());
        if plugin_first {
            warped = self.afw.record(
                &self.device,
                &self.queue,
                &self.list,
                frame,
                other,
                stereo.bars,
                stereo.afw_baseline,
            );
        }
        let mut own_made = false;
        if cfg.own_other_eye && warped.is_none() {
            warped = self.own.record(
                &self.device,
                &self.list,
                frame,
                other,
                stereo.bars,
                stereo.afw_baseline,
            );
            own_made = warped.is_some();
        }
        if warped.is_none() && cfg.puredark && !plugin_first {
            warped = self.afw.record(
                &self.device,
                &self.queue,
                &self.list,
                frame,
                other,
                stereo.bars,
                stereo.afw_baseline,
            );
        }
        // The plugin set its own heaps and signatures: `begin`'s again.
        let a = self.next_allocator;
        let mut srv_gpu = self.srv_heap.GetGPUDescriptorHandleForHeapStart();
        srv_gpu.ptr += (a * VIEWS * self.srv_size) as u64;
        let mut own_old = false;
        if let Some(w) = &warped {
            // (0.5.20) The warped eye's table: t0 its own last real picture (`other`, drawn for
            // that eye, same size) or the frame, t1 the plugin's coverage (its alpha read as red),
            // t2 the plugin's picture, t3 the coverage again.
            let base = self.srv_heap.GetCPUDescriptorHandleForHeapStart().ptr
                + (a * VIEWS + WARP_TABLE) * self.srv_size;
            let at = |k: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: base + k * self.srv_size,
            };
            let old = other.filter(|o| {
                drawn_for(o.eye) == Some(1 - e)
                    && o.width == frame.width
                    && o.height == frame.height
            });
            let first = old.unwrap_or(frame);
            self.device
                .CreateShaderResourceView(&first.tex, Some(&srv_desc(first.format)), at(0));
            let coverage = w.raw.as_ref().unwrap_or(&w.tex);
            let mut alpha = srv_desc(w.format);
            // D3D12_ENCODE_SHADER_4_COMPONENT_MAPPING(3, 3, 3, 3): every component reads alpha.
            alpha.Shader4ComponentMapping = 3 | (3 << 3) | (3 << 6) | (3 << 9) | (1 << 12);
            self.device
                .CreateShaderResourceView(coverage, Some(&alpha), at(1));
            self.device
                .CreateShaderResourceView(&w.tex, Some(&srv_desc(w.format)), at(2));
            self.device
                .CreateShaderResourceView(coverage, Some(&alpha), at(3));
            // (0.5.24) Filled and checked by the plugin's pass: shown as it is.
            own_old = old.is_some() && w.raw.is_some() && !w.checked;
            self.warped = true;
            self.own_made = own_made;
        }
        self.list.SetGraphicsRootSignature(&self.root);
        self.list.SetDescriptorHeaps(&[Some(self.srv_heap.clone())]);
        self.list.SetGraphicsRootDescriptorTable(0, srv_gpu);
        self.list
            .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        warped.map(|w| (e, w, own_old))
    }

    /// Waits (at most `ms`) until the card has got to `value` of our fence. Returns whether it has.
    fn wait_for(&self, value: u64, ms: u32) -> bool {
        if self.completed() >= value {
            return true;
        }
        // SAFETY: plain calls on live objects; the event is ours.
        unsafe {
            // (0.5.62) A wait before this one that gave up leaves its event to come: put out first,
            // and what counts is the fence.
            let _ = ResetEvent(self.event);
            self.read_fence
                .SetEventOnCompletion(value, self.event)
                .is_ok()
                && WaitForSingleObject(self.event, ms) == WAIT_OBJECT_0
                && self.completed() >= value
        }
    }

    /// Waits (at most `ms`) until the card has finished every draw sent. Returns whether it has.
    pub(crate) fn wait_idle(&mut self, ms: u32) -> bool {
        if !self.wait_for(self.last_signalled, ms) {
            log!("headset: the card did not finish the last draw in {ms} ms");
            return false;
        }
        self.keep.clear();
        true
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        if !self.wait_idle(1000) {
            // Rather leaked than freed under the card.
            for (_, tex) in self.keep.drain(..) {
                std::mem::forget(tex);
            }
            if let Some(t) = self.targets.take() {
                std::mem::forget(t);
            }
            if let Some(t) = self.eyes.take() {
                std::mem::forget(t);
            }
            if let Some(t) = self.ui.take() {
                std::mem::forget(t);
            }
            std::mem::forget(self.memory.take());
            std::mem::forget(self.thin.take());
            std::mem::forget(self.quick.take());
            std::mem::forget(self.quick_pso.take());
            std::mem::forget(self.mark_pso.take());
            std::mem::forget(self.smooth.take());
            std::mem::forget(std::mem::take(&mut self.timer));
            std::mem::forget(std::mem::take(&mut self.own));
            std::mem::forget(std::mem::replace(&mut self.afw, crate::afw::Afw::new()));
        }
        // SAFETY: the event is ours and no longer waited on.
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

#[cfg(test)]
#[path = "render_cost_tests.rs"]
mod cost_tests;

/// Checks of the stereo picture on this PC's card, without the game or a headset.
///
/// `cargo test --release stereo_offline -- --ignored --nocapture` draws both eyes' pictures from
/// a dump of the game (`dump.rs`; folder in `VR_DUMP`) or, without one, from a made-up scene, and
/// writes them as BMP files into the folder in `VR_OUT`.
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::depth::Depth;
    use std::path::{Path, PathBuf};
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::System::LibraryLoader::LoadLibraryW;

    /// Held by a test for as long as it has the software card (WARP): one at a time. Windows' own
    /// `d3d10warp.dll` (10.0.19041) reads outside its memory now and then, in the threads where it
    /// makes machine code of the shaders, when several devices of one program draw at once. (Seen
    /// with the same test on 6 threads: always within a minute; on one thread: never. The game's
    /// card has a driver of its own and nothing of this.)
    pub(crate) fn one_software_card() -> std::sync::MutexGuard<'static, ()> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        // (A test that failed says so itself.)
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) unsafe fn run(
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        f: impl FnOnce(&ID3D12GraphicsCommandList),
    ) {
        let allocator: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            .unwrap();
        f(&list);
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().unwrap())]);
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        queue.Signal(&fence, 1).unwrap();
        let event = CreateEventW(None, false, false, None).unwrap();
        fence.SetEventOnCompletion(1, event).unwrap();
        assert_eq!(
            WaitForSingleObject(event, 20_000),
            WAIT_OBJECT_0,
            "the card did not finish"
        );
        let _ = CloseHandle(event);
    }

    pub(crate) fn tex_desc(
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        flags: D3D12_RESOURCE_FLAGS,
    ) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: flags,
        }
    }

    pub(crate) unsafe fn committed(
        device: &ID3D12Device,
        kind: D3D12_HEAP_TYPE,
        desc: &D3D12_RESOURCE_DESC,
        state: D3D12_RESOURCE_STATES,
    ) -> ID3D12Resource {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: kind,
            ..Default::default()
        };
        let mut res: Option<ID3D12Resource> = None;
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut res)
            .unwrap();
        res.unwrap()
    }

    pub(crate) fn buffer_desc(bytes: u64) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Alignment: 0,
            Width: bytes,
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
        }
    }

    unsafe fn location(
        res: &ID3D12Resource,
        fp: Option<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    ) -> D3D12_TEXTURE_COPY_LOCATION {
        match fp {
            Some(fp) => D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(std::mem::transmute_copy(res)),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: fp,
                },
            },
            None => D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(std::mem::transmute_copy(res)),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            },
        }
    }

    /// A texture holding `data` (rows of `width` pixels of 4 bytes), readable by a pixel shader.
    pub(crate) unsafe fn upload(
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        data: &[u8],
    ) -> ID3D12Resource {
        assert_eq!(data.len(), width as usize * height as usize * 4);
        let desc = tex_desc(width, height, format, D3D12_RESOURCE_FLAG_NONE);
        let tex = committed(
            device,
            D3D12_HEAP_TYPE_DEFAULT,
            &desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut total = 0u64;
        device.GetCopyableFootprints(&desc, 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
        let staging = committed(
            device,
            D3D12_HEAP_TYPE_UPLOAD,
            &buffer_desc(total),
            D3D12_RESOURCE_STATE_GENERIC_READ,
        );
        let mut at: *mut c_void = std::ptr::null_mut();
        staging.Map(0, None, Some(&mut at)).unwrap();
        for y in 0..height as usize {
            let row = &data[y * width as usize * 4..(y + 1) * width as usize * 4];
            std::ptr::copy_nonoverlapping(
                row.as_ptr(),
                (at as *mut u8).add(fp.Offset as usize + y * fp.Footprint.RowPitch as usize),
                row.len(),
            );
        }
        staging.Unmap(0, None);
        run(device, queue, |list| {
            list.CopyTextureRegion(
                &location(&tex, None),
                0,
                0,
                0,
                &location(&staging, Some(fp)),
                None,
            );
            list.ResourceBarrier(&[crate::capture::transition(
                &tex,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            )]);
        });
        tex
    }

    /// The pixels of a texture in `state`, row by row.
    pub(crate) unsafe fn download(
        device: &ID3D12Device,
        queue: &ID3D12CommandQueue,
        tex: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
    ) -> Vec<u8> {
        let desc = tex.GetDesc();
        let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let (mut total, mut row) = (0u64, 0u64);
        let (fp_at, row_at) = (Some(&raw mut fp), Some(&raw mut row));
        device.GetCopyableFootprints(&desc, 0, 1, 0, fp_at, None, row_at, Some(&mut total));
        let staging = committed(
            device,
            D3D12_HEAP_TYPE_READBACK,
            &buffer_desc(total),
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        run(device, queue, |list| {
            list.ResourceBarrier(&[crate::capture::transition(
                tex,
                state,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            list.CopyTextureRegion(
                &location(&staging, Some(fp)),
                0,
                0,
                0,
                &location(tex, None),
                None,
            );
            list.ResourceBarrier(&[crate::capture::transition(
                tex,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                state,
            )]);
        });
        let mut at: *mut c_void = std::ptr::null_mut();
        staging.Map(0, None, Some(&mut at)).unwrap();
        let width = row as usize;
        let mut out = Vec::with_capacity(width * desc.Height as usize);
        for y in 0..desc.Height as usize {
            out.extend_from_slice(std::slice::from_raw_parts(
                (at as *const u8).add(fp.Offset as usize + y * fp.Footprint.RowPitch as usize),
                width,
            ));
        }
        staging.Unmap(0, None);
        out
    }

    /// A 24-bit BMP of RGBA rows.
    pub(crate) fn write_bmp(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        let row = (width as usize * 3).div_ceil(4) * 4;
        let mut out = Vec::with_capacity(54 + row * height as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((54 + row * height as usize) as u32).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(width as i32).to_le_bytes());
        out.extend_from_slice(&(-(height as i32)).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&[0; 24]);
        for y in 0..height as usize {
            let mut n = 0;
            for x in 0..width as usize {
                let p = &rgba[(y * width as usize + x) * 4..];
                out.extend_from_slice(&[p[2], p[1], p[0]]);
                n += 3;
            }
            out.resize(out.len() + row - n, 0);
        }
        std::fs::write(path, out).unwrap();
    }

    /// A made-up scene: a far wall with a grid, a box 2 m away, a thin pole 1 m away and a box
    /// 0.4 m away at the bottom. Returns the picture (RGBA), the depth (near / z) and their sizes.
    pub(crate) fn scene(near: f32) -> (Vec<u8>, (u32, u32), Vec<f32>, (u32, u32), (u32, u32)) {
        let (w, h) = (1920u32, 1080u32);
        let (dw, dh, used_h) = (960u32, 544u32, 540u32);
        let mut color = vec![0u8; (w * h * 4) as usize];
        let mut depth = vec![0f32; (dw * dh) as usize];
        // What is at a point of the picture (u, v in 0..1): colour and distance in metres.
        let at = |u: f32, v: f32| -> ([u8; 3], f32) {
            if (0.47..0.4762).contains(&u) && v > 0.1 {
                return ([250, 240, 60], 1.0); // the pole
            }
            if (0.55..0.85).contains(&u) && v > 0.72 {
                let stripe = ((u * 60.0) as i32 + (v * 34.0) as i32) % 2 == 0;
                return (if stripe { [230, 70, 60] } else { [120, 30, 30] }, 0.4);
            }
            if (0.2..0.4).contains(&u) && (0.3..0.7).contains(&v) {
                let stripe = ((u * 80.0) as i32) % 2 == 0;
                return (
                    if stripe {
                        [60, 110, 230]
                    } else {
                        [30, 50, 120]
                    },
                    2.0,
                );
            }
            let line = ((u * 1920.0) as i32 % 64 < 2) || ((v * 1080.0) as i32 % 64 < 2);
            let shade = (60.0 + 120.0 * u) as u8;
            (
                if line {
                    [245, 245, 245]
                } else {
                    [shade, (200.0 - 100.0 * v) as u8, 90]
                },
                20.0,
            )
        };
        for y in 0..h {
            for x in 0..w {
                let (c, _) = at((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                let i = ((y * w + x) * 4) as usize;
                color[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        for y in 0..used_h {
            for x in 0..dw {
                let (_, z) = at(
                    (x as f32 + 0.5) / dw as f32,
                    (y as f32 + 0.5) / used_h as f32,
                );
                depth[(y * dw + x) as usize] = near / z;
            }
        }
        (color, (w, h), depth, (dw, dh), (dw, used_h))
    }

    pub(crate) fn info_value(text: &str, key: &str) -> Option<f32> {
        text.lines().find_map(|l| {
            l.split_once('=')
                .filter(|(k, _)| k.trim() == key)
                .and_then(|(_, v)| v.trim().parse().ok())
        })
    }

    /// The game's interface with its markers in parts (`math::markers_at`), on the software card:
    /// what is written about a marker is taken out of the rows shown over the world and goes to a
    /// part of its own; with nothing written the rows are whole. `VR_UI`: a folder with pictures of
    /// the interface (`*.rgba`, 1920 x 1080) to draw too, into `*.parts`.
    #[test]
    fn the_markers_are_drawn_in_parts() {
        let _one = one_software_card();
        const W: usize = 1920;
        const H: usize = 1080;
        let card = crate::math::card_part(crate::math::UI_SHAPE);
        let icon = |x: usize, y: usize| (300..340).contains(&x) && (500..540).contains(&y);
        // A second icon where the writing goes when there is any.
        let hid = |x: usize, y: usize| (1200..1240).contains(&x) && (500..580).contains(&y);
        let boxed = |x: usize, y: usize| (1030..1566).contains(&x) && (400..680).contains(&y);
        let made = |written: bool| -> Vec<u8> {
            (0..W * H)
                .flat_map(|i| {
                    let (x, y) = (i % W, i / W);
                    if written && boxed(x, y) {
                        [32, 32, 44, 255]
                    } else if icon(x, y) || hid(x, y) {
                        [200, 100, 50, 255]
                    } else {
                        [0; 4]
                    }
                })
                .collect()
        };
        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory4 =
                windows::Win32::Graphics::Dxgi::CreateDXGIFactory1().unwrap();
            let adapter: windows::Win32::Graphics::Dxgi::IDXGIAdapter =
                factory.EnumWarpAdapter().unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(
                &adapter,
                windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0,
                &mut device,
            )
            .unwrap();
            let device = device.unwrap();
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
                .unwrap();
            let rgba = DXGI_FORMAT_R8G8B8A8_UNORM;
            let mut renderer = Renderer::new(&device).unwrap();
            let target = |w: u32, h: u32| {
                committed(
                    &device,
                    D3D12_HEAP_TYPE_DEFAULT,
                    &tex_desc(w, h, rgba, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET),
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )
            };
            let room = crate::math::markers_room(H as u32);
            let (both, panel) = (target(64, 36), target(W as u32, H as u32 + room));
            renderer
                .set_targets(&[both.as_raw()], rgba, 64, 36)
                .unwrap();
            renderer
                .set_ui_targets(&[panel.as_raw()], rgba, W as u32, H as u32, room)
                .unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let mut value = 0;
            let mut view = None;
            let no_bars = std::cell::Cell::new(false);
            let mut draw = |data: &[u8], markers: bool, view| -> Vec<u8> {
                let tex = upload(&device, &queue, W as u32, H as u32, rgba, data);
                let frame = Frame {
                    tex: tex.clone(),
                    slot: 0,
                    fence_value: 0,
                    serial: 1,
                    width: W as u32,
                    height: H as u32,
                    format: rgba,
                    head_driven: true,
                    pose_seq: 0,
                    ui: Some(crate::capture::Ui {
                        tex,
                        width: W as u32,
                        height: H as u32,
                        format: rgba,
                        shape: crate::math::UI_SHAPE,
                    }),
                    fov_deg: 99.0,
                    depth: None,
                    eye: 0,
                    stamp: 0,
                    cam: None,
                    aspect: 1.411,
                    shift: [0.0; 2],
                };
                let look = UiLook {
                    alpha: 0,
                    brightness: 1.0,
                    hide_center: 0.0,
                    no_bars: no_bars.get(),
                    markers,
                    view,
                };
                value += 1;
                assert!(renderer.ready());
                renderer
                    .draw(0, &frame, Some((0, look)), &fence, value)
                    .unwrap();
                assert!(renderer.wait_idle(20_000));
                download(&device, &queue, &panel, D3D12_RESOURCE_STATE_RENDER_TARGET)
            };
            let [all, alone, over_radar] =
                crate::math::markers_at(W as u32, H as u32, crate::math::UI_SHAPE);
            let top = crate::math::markers_rows(crate::math::UI_SHAPE)[0] * H as f32;
            // A pixel of the interface, in the rows over the world and in the part alone.
            let over = |p: &[u8], x: usize, y: usize| {
                let i = ((all[1] as usize + y - top.round() as usize) * W + x) * 4;
                [p[i], p[i + 1], p[i + 2], p[i + 3]]
            };
            let by = |p: &[u8], x: usize, y: usize| {
                let (cx, cy) = (card[0] * W as f32, card[1] * H as f32);
                let y = alone[1] as usize + y - cy.round() as usize;
                let i = (y * W + x - cx.round() as usize) * 4;
                [p[i], p[i + 1], p[i + 2], p[i + 3]]
            };
            let orange = [200, 100, 50, 255];
            let with = draw(&made(true), true, view);
            assert_eq!(over(&with, 320, 520), orange);
            assert_eq!(over(&with, 1220, 520), [0; 4]);
            assert_eq!(over(&with, 1300, 600), [0; 4]);
            assert_eq!(by(&with, 1300, 600), [32, 32, 44, 255]);
            assert_eq!(by(&with, 1300, 700), [0; 4]);
            assert_eq!(with[..W * H * 4], made(true)[..]);
            let without = draw(&made(false), true, view);
            assert_eq!(over(&without, 320, 520), orange);
            assert_eq!(over(&without, 1220, 520), orange);
            assert_eq!(by(&without, 1220, 520), [0; 4]);
            // Closed: the interface alone, nothing left below.
            let closed = draw(&made(true), false, view);
            assert_eq!(closed[..W * H * 4], made(true)[..]);
            assert!(closed[W * H * 4..].iter().all(|b| *b == 0));

            // (0.5.95) With the camera known, the icon the writing covers is shown where it was
            // seen before, also with the head turned; not once the player has gone far, and
            // nothing is left of it when it goes away with nothing written.
            let tan = (1.652f32, 1.171f32);
            let camera = |yaw: f32, x: f32| {
                let (s, c) = yaw.to_radians().sin_cos();
                let cam = crate::cam::Cam {
                    eye: 0,
                    fov_deg: 99.0,
                    near: 0.05,
                    far: 1000.0,
                    pose_seq: 0,
                    m: [
                        c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, 6.0, 7.0, 1.0,
                    ],
                    aspect: 1.411,
                    shift: [0.0; 2],
                };
                Some((cam, tan))
            };
            let close = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6);
            view = camera(0.0, 0.0);
            draw(&made(false), true, view);
            let kept = draw(&made(true), true, view);
            assert!(close(over(&kept, 1220, 520), orange));
            // (0.5.97) Whole, also when it was only seen there.
            assert!(close(over(&kept, 1220, 570), orange));
            assert_eq!(over(&kept, 1300, 600), [0; 4]);
            assert_eq!(by(&kept, 1300, 600), [32, 32, 44, 255]);
            // Turned 5 degrees to the right (yaw clockwise from north): it is that much further left.
            let kept = draw(&made(true), true, camera(5.0, 0.5));
            let t = (1220.0 / 960.0 - 1.0) * tan.0;
            let x = ((t.atan() - 5f32.to_radians()).tan() / tan.0 + 1.0) * 960.0;
            assert!(x > 1040.0 && close(over(&kept, x as usize, 520), orange));
            assert_eq!(over(&kept, 1220, 520), [0; 4]);
            let far = draw(&made(true), true, camera(0.0, 20.0));
            assert_eq!(over(&far, 1220, 520), [0; 4]);
            draw(&made(false), true, view);
            draw(&vec![0; W * H * 4], true, view);
            let gone = draw(&made(true), true, view);
            assert_eq!(over(&gone, 1220, 520), [0; 4]);
            // What can be done with it, written a moment before its box: not remembered, at any
            // height it goes down through.
            for top in (556..700).step_by(9) {
                let mut p = vec![0; W * H * 4];
                for y in top..top + 27 {
                    for x in (1053..1083).chain(1092..1240) {
                        p[(y * W + x) * 4..][..4].copy_from_slice(&[120; 4]);
                    }
                }
                draw(&p, true, view);
                let after = draw(&made(true), true, view);
                assert_eq!(over(&after, 1200, top + 12), [0; 4], "{top}");
            }

            // An icon at the radar's top edge: whole on the panel. Without the radar, in the world.
            let radar = |there: bool| {
                let mut p = made(false);
                for y in 795..990 {
                    for x in (32..450).filter(|_| there || y < 830) {
                        let edge = (200..240).contains(&x) && y < 830;
                        if there || edge {
                            let c = if edge {
                                [200, 100, 50, 255]
                            } else {
                                [90, 110, 90, 255]
                            };
                            p[(y * W + x) * 4..][..4].copy_from_slice(&c);
                        }
                    }
                }
                p
            };
            let part = |p: &[u8], x: usize, y: usize| {
                let from = (0.75 - crate::math::RADAR_OVER) * H as f32;
                let y = over_radar[1] as usize + y - from.round() as usize;
                let i = (y * W + over_radar[0] as usize + x) * 4;
                [p[i], p[i + 1], p[i + 2], p[i + 3]]
            };
            let there = draw(&radar(true), true, view);
            assert_eq!(over(&there, 220, 800), [0; 4]);
            assert_eq!(part(&there, 220, 800), orange);
            assert_eq!(part(&there, 100, 780), [0; 4]);
            let not = draw(&radar(false), true, view);
            assert_eq!(over(&not, 220, 800), orange);
            assert_eq!(part(&not, 220, 800), [0; 4]);

            // (0.5.106) The cinema bars of a cutscene, 54 rows each; words on the lower one and over
            // the picture; `everywhere`: what the game covers all of it with.
            let scene = |everywhere: u8| {
                let mut p = [0, 0, 0, everywhere].repeat(W * H);
                for y in (0..54).chain(H - 54..H) {
                    for x in 0..W {
                        p[(y * W + x) * 4 + 3] = 255;
                    }
                }
                for (y0, y1) in [(900, 930), (1040, 1060)] {
                    for y in y0..y1 {
                        for x in 800..1100 {
                            let c = if x < 820 { [0, 0, 0, 255] } else { [230; 4] };
                            p[(y * W + x) * 4..][..4].copy_from_slice(&c);
                        }
                    }
                }
                p
            };
            let at = |p: &[u8], x: usize, y: usize| {
                let i = (y * W + x) * 4;
                [p[i], p[i + 1], p[i + 2], p[i + 3]]
            };
            assert_eq!(draw(&scene(0), false, None)[..W * H * 4], scene(0)[..]);
            no_bars.set(true);
            let clear = draw(&scene(0), false, None);
            for y in [2, 30, 52, H - 52, H - 3] {
                assert_eq!(at(&clear, 300, y), [0; 4], "row {y}");
            }
            assert!(close(at(&clear, 900, 1050), [230; 4]));
            assert!(close(at(&clear, 900, 915), [230; 4]));
            assert_eq!(at(&clear, 810, 915), [0, 0, 0, 255]);
            // Half way to black, the bars go with the rest; all black (or a menu) is left as it is.
            let half = draw(&scene(128), false, None);
            assert!(close(at(&half, 300, 30), [0, 0, 0, 128]));
            assert!(close(at(&half, 300, 540), [0, 0, 0, 128]));
            assert_eq!(draw(&scene(255), false, None)[..W * H * 4], scene(255)[..]);
            // Without bars nothing changes.
            assert_eq!(draw(&made(true), false, None)[..W * H * 4], made(true)[..]);
            no_bars.set(false);

            for e in std::env::var("VR_UI")
                .into_iter()
                .flat_map(|d| std::fs::read_dir(d).unwrap())
            {
                let path = e.unwrap().path();
                if path.extension().is_some_and(|x| x == "rgba") {
                    let data = std::fs::read(&path).unwrap();
                    std::fs::write(path.with_extension("parts"), draw(&data, true, None)).unwrap();
                }
            }
        }
    }

    #[test]
    fn steps_are_the_depth_points_the_largest_move_crosses() {
        // The play file's cap in a square view: 0.0155 of 1440 points.
        assert_eq!(steps_for(0.0155, 1440, 48), 23);
        // Never more than asked for, never fewer than the least there is.
        assert_eq!(steps_for(0.06, 1440, 48), 48);
        assert_eq!(steps_for(0.001, 1440, 48), 8);
        assert_eq!(steps_for(0.0155, 0, 48), 8);
        assert_eq!(steps_for(f32::NAN, 1440, 4), 8);
    }

    #[test]
    #[ignore]
    fn stereo_offline() {
        let out = PathBuf::from(std::env::var("VR_OUT").unwrap_or_else(|_| ".".into()));
        std::fs::create_dir_all(&out).unwrap();
        let near: f32 = std::env::var("VR_NEAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.12);
        let strength: f32 = std::env::var("VR_STRENGTH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        let steps: u32 = std::env::var("VR_STEPS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(48);
        let max_shift: f32 = std::env::var("VR_MAX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.03);
        let eye_width: u32 = std::env::var("VR_WIDTH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1920);
        let mut fov_deg = 104.0f32;
        let mut shape = 0.0f32;
        let fill: f32 = std::env::var("VR_FILL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        let fill_margin_px: f32 = std::env::var("VR_MARGIN_PX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        let fill_blur_px: f32 = std::env::var("VR_BLUR_PX")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        let bars: Option<f32> = std::env::var("VR_BARS").ok().and_then(|v| v.parse().ok());

        // The game's picture and depth: a dump when there is one, else the made-up scene.
        let dump = std::env::var("VR_DUMP")
            .ok()
            .map(PathBuf::from)
            .filter(|d| d.join("estereo_info.txt").is_file());
        let (color, (w, h), format, depth, (dw, dh), used) = match &dump {
            Some(dir) => {
                let info = std::fs::read_to_string(dir.join("estereo_info.txt")).unwrap();
                let get = |k: &str| info_value(&info, k).unwrap() as u32;
                let name = |k: &str| {
                    info.lines()
                        .find_map(|l| {
                            l.split_once('=')
                                .filter(|(a, _)| a.trim() == k)
                                .map(|(_, v)| v.trim().to_string())
                        })
                        .unwrap()
                };
                let (w, h, dw, dh) = (
                    get("color_width"),
                    get("color_height"),
                    get("depth_width"),
                    get("depth_height"),
                );
                let color = std::fs::read(dir.join(name("color"))).unwrap();
                let bytes = std::fs::read(dir.join(name("depth"))).unwrap();
                let depth: Vec<f32> = bytes
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                if let Some(f) = info_value(&info, "fov_deg").filter(|f| *f >= 30.0) {
                    fov_deg = f;
                }
                shape = info_value(&info, "aspect").unwrap_or(0.0);
                (
                    color,
                    (w, h),
                    DXGI_FORMAT(get("color_format") as i32),
                    depth,
                    (dw, dh),
                    (get("depth_used_width"), get("depth_used_height")),
                )
            }
            None => {
                let (color, size, depth, dsize, used) = scene(near);
                (color, size, DXGI_FORMAT_R8G8B8A8_UNORM, depth, dsize, used)
            }
        };
        let (eye_w, eye_h) = (
            eye_width,
            (u64::from(h) * u64::from(eye_width) / u64::from(w)) as u32,
        );
        let aspect = crate::capture::view_aspect(shape, w, h);
        let (th, _) = crate::math::fov_tangents(fov_deg, aspect, false, 1.0);
        // VR_STEPS_AUTO=1: `stereo_steps_auto`.
        let steps = if std::env::var("VR_STEPS_AUTO").is_ok_and(|v| v == "1") {
            steps_for(max_shift, used.0, steps)
        } else {
            steps
        };
        let stereo = Stereo {
            k: crate::math::stereo_shift(0.064 * strength, near, th),
            max_shift,
            steps,
            inverted: true,
            show_depth: false,
            // The made-up scene has no bars; the game's picture has the ones the host takes.
            fill,
            fill_margin_px,
            fill_blur_px,
            // VR_WIDE: `stereo_fill_wide`; VR_KNEE: `stereo_knee`.
            fill_wide: std::env::var("VR_WIDE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
            knee: std::env::var("VR_KNEE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
            bars: bars.unwrap_or(if dump.is_some() { 49.0 / 3840.0 } else { 0.0 }),
            alternate: false,
            pure: false,
            aim: 0.0,
            // VR_FAR: `stereo_car_far` (metres), as in a vehicle.
            flat: crate::math::flat_depths(
                near,
                std::env::var("VR_FAR")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0),
            ),
            held: Held::default(),
            // VR_THIN: `stereo_thin`.
            thin: std::env::var("VR_THIN")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            posts: true,
            // VR_SMOOTH: `stereo_smooth`.
            smooth: std::env::var("VR_SMOOTH")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
            steady: 0.0,
            steady_wide: false,
            whole: 0,
            quick: false,
            afw_baseline: 0.0,
            blurred: false,
        };
        // Alternate eyes: VR_EYE (1 left, 2 right) the eye the dump was drawn for, and
        // VR_DUMP_OTHER a dump of the picture before it (drawn for the other eye).
        let eye_of_dump: u8 = std::env::var("VR_EYE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let other_dump = std::env::var("VR_DUMP_OTHER")
            .ok()
            .map(PathBuf::from)
            .filter(|d| d.join("estereo_info.txt").is_file());
        println!("picture {w}x{h} format {}, depth {dw}x{dh} (used {used:?}), fov {fov_deg}, eyes {eye_w}x{eye_h}, {stereo:?}", format.0);
        let (lo, hi) = depth
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(*d), hi.max(*d)));
        println!("depth values from {lo} to {hi}");

        // SAFETY: Direct3D 12 calls on objects made here.
        unsafe {
            LoadLibraryW(w!("d3d12.dll")).unwrap();
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            let device = device.unwrap();
            let mut renderer = Renderer::new(&device).unwrap();
            let queue = renderer.queue().clone();

            let color_tex = upload(&device, &queue, w, h, format, &color);
            let depth_bytes: Vec<u8> = depth.iter().flat_map(|d| d.to_le_bytes()).collect();
            let depth_tex = upload(&device, &queue, dw, dh, DXGI_FORMAT_R32_FLOAT, &depth_bytes);
            let target = |w: u32, h: u32| {
                committed(
                    &device,
                    D3D12_HEAP_TYPE_DEFAULT,
                    &tex_desc(
                        w,
                        h,
                        DXGI_FORMAT_R8G8B8A8_UNORM,
                        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    ),
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )
            };
            let (left, right, both) = (
                target(eye_w, eye_h),
                target(eye_w, eye_h),
                target(eye_w, eye_h),
            );
            renderer
                .set_eye_targets(
                    [&[left.as_raw()], &[right.as_raw()]],
                    DXGI_FORMAT_R8G8B8A8_UNORM,
                    eye_w,
                    eye_h,
                )
                .unwrap();
            renderer
                .set_targets(&[both.as_raw()], DXGI_FORMAT_R8G8B8A8_UNORM, eye_w, eye_h)
                .unwrap();

            let copy_fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let mut frame = Frame {
                tex: color_tex,
                slot: 0,
                fence_value: 0,
                serial: 1,
                width: w,
                height: h,
                format,
                head_driven: true,
                pose_seq: 0,
                ui: None,
                fov_deg,
                depth: Some(Depth {
                    frame: None,
                    tex: depth_tex,
                    serial: 1,
                    size: (dw, dh),
                    used,
                    made: std::time::Instant::now(),
                    motion: None,
                    jitter: [0.0; 2],
                    mv_scale: [1.0; 2],
                }),
                eye: eye_of_dump,
                stamp: 0,
                cam: None,
                aspect,
                shift: [0.0; 2],
            };
            // The other eye's last picture, from its own dump (same sizes).
            let other: Option<Frame> = other_dump.as_ref().map(|dir| {
                let info = std::fs::read_to_string(dir.join("estereo_info.txt")).unwrap();
                let name = |k: &str| {
                    info.lines()
                        .find_map(|l| {
                            l.split_once('=')
                                .filter(|(a, _)| a.trim() == k)
                                .map(|(_, v)| v.trim().to_string())
                        })
                        .unwrap()
                };
                let get = |k: &str| info_value(&info, k).unwrap() as u32;
                let c = std::fs::read(dir.join(name("color"))).unwrap();
                let d = std::fs::read(dir.join(name("depth"))).unwrap();
                let (ow, oh, odw, odh) = (
                    get("color_width"),
                    get("color_height"),
                    get("depth_width"),
                    get("depth_height"),
                );
                assert_eq!(
                    (ow, oh, odw, odh),
                    (w, h, dw, dh),
                    "the other dump has other sizes"
                );
                Frame {
                    tex: upload(&device, &queue, w, h, format, &c),
                    slot: 1,
                    fence_value: 0,
                    serial: 0,
                    width: w,
                    height: h,
                    format,
                    head_driven: true,
                    pose_seq: 0,
                    ui: None,
                    fov_deg,
                    depth: Some(Depth {
                        frame: None,
                        tex: upload(&device, &queue, dw, dh, DXGI_FORMAT_R32_FLOAT, &d),
                        serial: 0,
                        size: (dw, dh),
                        used: (get("depth_used_width"), get("depth_used_height")),
                        made: std::time::Instant::now(),
                        motion: None,
                        jitter: [0.0; 2],
                        mv_scale: [1.0; 2],
                    }),
                    eye: 3 - eye_of_dump.clamp(1, 2),
                    stamp: 0,
                    cam: None,
                    aspect,
                    shift: [0.0; 2],
                }
            });
            let value = std::cell::Cell::new(0u64);
            let shot = |renderer: &mut Renderer,
                        frame: &Frame,
                        other: Option<&Frame>,
                        how: &Stereo,
                        name: &str| {
                assert!(renderer.ready());
                value.set(value.get() + 1);
                let started = std::time::Instant::now();
                renderer
                    .draw_stereo([0, 0], frame, other, how, None, &copy_fence, value.get())
                    .unwrap();
                assert!(renderer.wait_idle(20_000));
                println!(
                    "{name}: both eyes drawn in {:.2} ms; on the card's clock {:?} ms (before the eyes, the eyes, the interface)",
                    started.elapsed().as_secs_f64() * 1000.0,
                    renderer.last_time()
                );
                for (eye, tex) in [("izq", &left), ("der", &right)] {
                    write_bmp(
                        &out.join(format!("{name}_{eye}.bmp")),
                        eye_w,
                        eye_h,
                        &download(&device, &queue, tex, D3D12_RESOURCE_STATE_RENDER_TARGET),
                    );
                }
            };
            shot(&mut renderer, &frame, None, &stereo, "estereo");
            // Timed again now that the pipelines are warm.
            shot(&mut renderer, &frame, None, &stereo, "estereo");
            // And many times, for the least: the card may be busy with something else.
            // VR_TIMES: how many times.
            let times: u32 = std::env::var("VR_TIMES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30);
            let mut least = f64::MAX;
            let mut card = [f64::MAX; 2];
            for _ in 0..times {
                value.set(value.get() + 1);
                assert!(renderer.ready());
                let started = std::time::Instant::now();
                renderer
                    .draw_stereo(
                        [0, 0],
                        &frame,
                        None,
                        &stereo,
                        None,
                        &copy_fence,
                        value.get(),
                    )
                    .unwrap();
                assert!(renderer.wait_idle(20_000));
                least = least.min(started.elapsed().as_secs_f64() * 1000.0);
                if let Some(t) = renderer.last_time() {
                    card = [card[0].min(t[0]), card[1].min(t[1])];
                }
            }
            println!("estereo: both eyes drawn in {least:.2} ms at the least, of {times} times");
            println!(
                "estereo: on the card's clock, at the least: {:.3} ms before the eyes, {:.3} ms the two eyes",
                card[0], card[1]
            );
            // What the copies at each present take (`capture.rs`): the picture's, and the
            // interface's of 3840 x 2560, as plain copies between textures of those sizes.
            let ticks = queue.GetTimestampFrequency().unwrap_or(0);
            if let Ok(mut timer) =
                crate::cardtime::Timer::new(&device, ticks, &crate::cardtime::COPIES)
            {
                for (what, cw, ch) in [("picture", w, h), ("interface", 3840, 2560)] {
                    let make = |state| {
                        committed(
                            &device,
                            D3D12_HEAP_TYPE_DEFAULT,
                            &tex_desc(cw, ch, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE),
                            state,
                        )
                    };
                    let from = make(D3D12_RESOURCE_STATE_COPY_SOURCE);
                    let to = make(D3D12_RESOURCE_STATE_COPY_DEST);
                    let mut least = f64::MAX;
                    for _ in 0..times {
                        let mut slot = 0;
                        run(&device, &queue, |list| {
                            let running = timer.start(list);
                            list.CopyResource(&to, &from);
                            slot = timer.stop(list, running);
                        });
                        if let Some(t) = timer.of(slot) {
                            least = least.min(t.iter().sum());
                        }
                    }
                    println!("estereo: a copy of the {what} ({cw}x{ch}) takes {least:.3} ms on the card's clock at the least");
                }
            }
            shot(
                &mut renderer,
                &frame,
                None,
                &Stereo {
                    show_depth: true,
                    ..stereo
                },
                "profundidad",
            );
            if eye_of_dump != 0 {
                let alt = Stereo {
                    alternate: true,
                    ..stereo
                };
                // The gaps filled as before (no picture of the other eye) and with it.
                shot(&mut renderer, &frame, None, &alt, "alternos_sin_previo");
                if let Some(o) = other.as_ref() {
                    shot(&mut renderer, &frame, Some(o), &alt, "alternos");
                    shot(
                        &mut renderer,
                        &frame,
                        Some(o),
                        &Stereo { pure: true, ..alt },
                        "alternos_puros",
                    );
                }
            }
            frame.depth = None;
            shot(&mut renderer, &frame, None, &stereo, "sin_profundidad");
            assert!(renderer.ready());
            renderer
                .draw(0, &frame, None, &copy_fence, value.get() + 1)
                .unwrap();
            assert!(renderer.wait_idle(20_000));
            write_bmp(
                &out.join("mono.bmp"),
                eye_w,
                eye_h,
                &download(&device, &queue, &both, D3D12_RESOURCE_STATE_RENDER_TARGET),
            );
        }
    }
}
