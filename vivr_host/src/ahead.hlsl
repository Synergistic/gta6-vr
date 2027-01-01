// (0.5.125) `move_between = true`: the game's last picture as it would look a part of a picture later
// (ahead.rs). Four passes over whole textures: how each point of the depth moves until then, what of that
// lands at each point of the later picture, where each is read in the last one, and that picture.
//
// Places are in depth points of the part in use ("points"): a point's own place, as the depth has it, is off
// by the jitter from where it is in the colours. Depth is the game's: near plane / distance, 0 far away.

cbuffer Constants : register(b0) {
    // The camera of the picture before seen from this one's (rows right, up, back, with the way between them):
    // all of it, and only the turn of the head; then the camera of the later picture.
    float4 before[3];
    float4 turned[3];
    float4 later[3];
    float2 extent;      // half the view at 1 m
    float2 lens;        // how far off the middle it is (parts of half the picture, right and up)
    float2 used;        // the depth's part in use, in points
    float2 size;        // the colours', in pixels
    float2 jitter;
    float2 motion_scale;
    float near_plane;
    float part;         // how much later: 0 this picture, 1 the next
    float leads;        // pictures from this one back to the one `back` is to lead to (0: this one)
    float held;         // things this near (m) that move by themselves stay as they are (0: none)
};
Texture2D<float> depths : register(t0);
Texture2D<float2> motion : register(t1);
Texture2D<float4> colors : register(t2);
Texture2D<float4> moves : register(t3);   // (ps_moves) x, y: the move; z: the depth it is of
Texture2D<float2> places : register(t4);  // (ps_places) from where it is read to the point itself
Texture2D<float4> landings : register(t5); // (ps_lands) x, y: as `places`; z: its depth, -1: nothing lands
SamplerState smooth_clamp : register(s0);

struct V { float4 pos : SV_Position; };
V vs(uint id : SV_VertexID) {
    V o;
    o.pos = float4(id == 1 ? 3.0 : -1.0, id == 2 ? 3.0 : -1.0, 0.0, 1.0);
    return o;
}

// Where the other camera sees what is at `at` with the depth `z`.
float2 seen(float4 rows[3], float2 at, float z) {
    float3 v = float3(((at / used * 2 - 1) * float2(1, -1) + lens) * extent, -1);
    float3 q = float3(dot(rows[0].xyz, v), dot(rows[1].xyz, v), dot(rows[2].xyz, v));
    q += float3(rows[0].w, rows[1].w, rows[2].w) * (z / near_plane);
    if (-q.z <= 0.05) return at;
    return (0.5 + float2(0.5, -0.5) * (q.xy / -q.z / extent - lens)) * used;
}

int2 inside(float2 p) { return int2(clamp(floor(p), 0, used - 1)); }

// --- 1: how each point moves ---

// The distances below are for a depth of 1280 points across: in a finer one all goes by more of them.
float finer() { return max(used.x / 1280, 1); }

// What is very fast goes on by less than it went: what it would uncover is not in the picture. It grows ever
// slower past FREE points in a picture and never gets to MOST, without a step, so that a thing that is only
// partly so fast does not tear. A car that passes close by goes by 50 to 140 points: held back it stands
// behind its place and jumps there with each new picture, a double of it for an eye that follows it. (Measured
// on a taxi: off by 23 of 255 with 32 and 64, by 15 with these, and the gaps behind it are no worse.)
static const float FREE = 96;
static const float MOST = 192;
float2 tamed(float2 v) {
    float l = length(v), least = FREE * finer(), most = MOST * finer();
    if (l <= least) return v;
    return v / l * (least + (most - least) * (1 - exp((least - l) / (most - least))));
}

float light(float2 at) {
    return dot(colors.Load(int3(clamp(at * size / used, 0, size - 1), 0)).rgb, float3(0.3, 0.6, 0.1));
}

// The depth has lines on a car's glass, nearer than 1.3 m and a point or two wide, which are not seen in the
// colours: what is seen there is the street behind, and it must not go with the car. (A wiper is as thin, but
// is seen: darker than both sides.)
bool unseen_line(int2 p, float z) {
    static const int2 across[4] = { int2(2, 0), int2(0, 2), int2(2, 2), int2(2, -2) };
    float2 at = float2(p) + 0.5 - jitter;
    bool is = false;
    [unroll] for (int n = 0; n < 4; n++) {
        int2 a = across[n];
        [branch] if (!is && depths.Load(int3(inside(p - a), 0)) < z * 0.7
                         && depths.Load(int3(inside(p + a), 0)) < z * 0.7)
            is = light(at) >= min(light(at - a), light(at + a)) - 0.04;
    }
    return is;
}

// Of the nearest thing among the nine points around: the soft edge of a thing in the colours is a pixel or two
// wide, and goes with it.
float4 ps_moves(V i) : SV_Target {
    int2 p = int2(i.pos.xy);
    int2 from = p;
    float z = -1;
    [unroll] for (int y = -1; y <= 1; y++) {
        [unroll] for (int x = -1; x <= 1; x++) {
            int2 q = inside(p + int2(x, y));
            float d = depths.Load(int3(q, 0));
            if (d > z) { z = d; from = q; }
        }
    }
    [branch] if (z > near_plane / 1.3 && unseen_line(from, z)) {
        float most = z * 0.7, behind = -1;
        [unroll] for (int n = 0; n < 9; n++) {
            int2 q = inside(p + int2(n % 3 - 1, n / 3 - 1));
            float d = depths.Load(int3(q, 0));
            if (d > behind && d < most) { behind = d; from = q; }
        }
        if (behind >= 0) z = behind;
    }
    float2 at = float2(from) + 0.5 - jitter;
    float2 m = motion.Load(int3(from, 0)) * motion_scale;
    float2 as_still = seen(later, at, z) - at;
    // (Written so that a motion that is not a number is out too.)
    bool known = all(abs(m) < 4000);
    // What does not move by itself is where the two cameras say. It goes where the later camera sees it.
    float off = known ? length(seen(before, at, z) - at - m) : 0;
    float own = smoothstep(0.15, 0.35, off);
    // The rest goes on as it went, the turn of the head apart (the headset does that); near things not, with
    // `held`: the arms, what is in them and the car round the player.
    float2 went = known ? seen(turned, at, 0) - at - m : 0;
    float stays = held > 0 ? smoothstep(near_plane / (held * 1.3), near_plane / held, z) : 0;
    float2 move = lerp(as_still, tamed(went) * part * (1 - stays), own);
    // (The halves of the texture are an eighth of a point apart there.)
    return float4(clamp(move, -256, 256), z, own);
}

// --- 2: what lands at a point of the later picture ---

float3 move_at(float2 p) { return moves.Load(int3(inside(p), 0)).xyz; }

// The moves between the four points around `p`; whether they are of one thing.
bool between(float2 p, out float2 move) {
    float2 c = floor(p - 0.5) + 0.5;
    float2 f = p - c;
    float3 a = move_at(c), b = move_at(c + float2(1, 0)), d = move_at(c + float2(0, 1)), e = move_at(c + 1);
    move = lerp(lerp(a.xy, b.xy, f.x), lerp(d.xy, e.xy, f.x), f.y);
    float2 apart = max(abs(a.xy - b.xy), max(abs(a.xy - d.xy), abs(a.xy - e.xy)));
    float near_one = max(max(a.z, b.z), max(d.z, e.z)), far_one = min(min(a.z, b.z), min(d.z, e.z));
    return near_one <= far_one * 1.2 && all(apart <= 4);
}

// What lands at `p`, the nearest of them: `by` leads from where it is now to `p`; its depth.
bool lands(float2 p, out float2 by, out float nearest) {
    // (What is further off than the first nine counts only if it is so fast that it may get here: the front of a
    // car that passes close by was cut off without them. To the sides only: above and below found next to nothing
    // more on the same car, for as much of the card again.)
    static const float2 around[13] = {
        float2(0, 0), float2(-6, 0), float2(6, 0), float2(0, -6), float2(0, 6),
        float2(-20, 0), float2(20, 0), float2(0, -20), float2(0, 20),
        float2(-44, 0), float2(44, 0), float2(-88, 0), float2(88, 0)
    };
    float3 first[13];
    float apart = 0;
    [unroll] for (int a = 0; a < 13; a++) {
        float2 off = a < 9 ? around[a] : around[a] * finer();
        first[a] = move_at(p + off);
        if (a >= 9 && length(first[a].xy) < 0.5 * length(off)) first[a] = float3(first[0].xy, -2);
        float2 d = abs(first[a].xy - first[0].xy);
        apart = max(apart, max(d.x, d.y));
    }
    by = first[0].xy;
    nearest = -1;
    // (Where all around moves alike, as nearly everywhere, one look is enough.)
    int looks = apart < 0.5 ? 1 : 13;
    [loop] for (int n = 0; n < looks; n++) {
        // (What goes as the middle does was looked at with it.)
        if (n > 0 && all(abs(first[n].xy - first[0].xy) < 0.5)) continue;
        // (Something landed already: only what is nearer can be before it. Nor what cannot get here.)
        if (first[n].z <= nearest * 1.02) continue;
        float2 g = first[n].xy, last = 0;
        float3 l = move_at(p - g);
        [loop] for (int k = 0; k < 6; k++) {
            if (all(abs(l.xy - g) < 0.05)) break;
            float2 next = l.xy;
            if (k % 3 == 2) {
                // Where things move the more the nearer they are (the road beside the car) each step is a part
                // of the one before: on to where they lead.
                float2 was = g - last, is = next - g;
                float2 q = clamp(is / (abs(was) > 0.05 ? was : 1e9), -0.9, 0.8);
                next += is * q / (1 - q);
            }
            last = g;
            g = next;
            l = move_at(p - g);
        }
        bool there = all(abs(l.xy - g) < 0.75);
        // There one point and the next go different ways, and what lands at `p` is between them.
        [branch] if (any(abs(l.xy - g) >= 0.05)) {
            float2 h, h2, h3, h4;
            bool whole = between(p - g, h);
            whole = between(p - h, h2) && whole;
            whole = between(p - h2, h3) && whole;
            whole = between(p - h3, h4) && whole;
            if (whole && all(abs(h4 - h3) < 0.5)) {
                g = h3;
                l = move_at(p - g);
                there = true;
            }
        }
        if (there && l.z > nearest * 1.02) { nearest = l.z; by = g; }
    }
    return nearest >= 0;
}

float4 ps_lands(V i) : SV_Target {
    float2 by;
    float z;
    bool there = lands(i.pos.xy, by, z);
    return float4(by, there ? z : -1, 0);
}

// --- 3: and what is put where nothing lands ---

// What lands at the point `p` is in, if anything, as found before.
bool landed(float2 p, out float2 by, out float z) {
    float4 l = landings.Load(int3(inside(p), 0));
    by = l.xy;
    z = l.z;
    return z >= 0;
}

// Beside a gap, in the later picture: how far from `p` along `way` something lands that is farther than `here`
// (1e6: not there), and where what is as far past the gap's edge as `p` is before it comes from, seen from `p`.
float beside(float2 p, float2 way, float here, out float2 by) {
    static const float steps[15] = { 1, 2, 3, 4, 6, 8, 11, 15, 20, 27, 36, 48, 64, 88, 120 };
    float missed = 0, far = here * 0.9, z, n = 0;
    float2 m;
    by = 0;
    [loop] for (int s = 0; s < 15; s++) {
        float2 q = p + way * steps[s];
        if (any(q < 0) || any(q >= used)) break;
        if (landed(q, m, z)) {
            // (Something near lands first: this way leads over it.)
            if (z <= far) { n = steps[s]; by = m; }
            break;
        }
        missed = steps[s];
    }
    if (n == 0) return 1e6;
    [loop] for (int t = 0; t < 5; t++) {
        if (n - missed <= 1.01) break;
        float middle = (n + missed) * 0.5;
        if (landed(p + way * middle, m, z) && z <= far) { n = middle; by = m; } else missed = middle;
    }
    float over = min(2 * n, n + 24);
    float2 o = p + way * over;
    if (all(o >= 0) && all(o < used) && landed(o, m, z) && z <= far) by = m - way * over;
    else by -= way * n;
    return n;
}

// Nothing lands at `p`: a near thing went from there. What is behind it shows: what is beside the gap, turned
// over at its edge, never the thing itself. First where the thing came from, one way for the whole gap: each
// point its own way breaks it into pieces.
float2 behind(float2 p) {
    static const float2 ways[8] = {
        float2(1, 0), float2(-1, 0), float2(0, 1), float2(0, -1),
        float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
    };
    float3 gone = move_at(p);
    float2 by, other;
    float l = length(gone.xy);
    if (l > 0.5 && beside(p, -gone.xy / l, gone.z, by) <= 2 * l + 4) return by;
    by = 0;
    float nearest = 1e6;
    [loop] for (int w = 0; w < 8; w++) {
        float n = beside(p, ways[w], gone.z, other);
        if (n < nearest) { nearest = n; by = other; }
    }
    return by;
}

// A crack in a thing whose parts go different ways (a wheel that turns, leaves): it lands on both sides of
// `p`. That thing closes it, and nothing from behind shines through.
bool cracked(float2 p, out float2 by) {
    static const float2 across[6] = {
        float2(3, 0), float2(0, 3), float2(7, 0), float2(0, 7), float2(13, 0), float2(0, 13)
    };
    float here = move_at(p).z;
    by = 0;
    [loop] for (int n = 0; n < 6; n++) {
        float2 a, b;
        float za, zb;
        if (landed(p - across[n], a, za) && landed(p + across[n], b, zb) && min(za, zb) > here * 0.8) {
            by = (a + b) * 0.5;
            return true;
        }
    }
    return false;
}

struct Placed {
    float2 by : SV_Target0;
    float depth : SV_Target1;
    float2 back : SV_Target2; // from a point of the later picture to where it was (as the game's motion)
};
Placed ps_places(V i) {
    Placed o;
    float z;
    [branch] if (!landed(i.pos.xy, o.by, z)) {
        float2 closed;
        o.by = cracked(i.pos.xy, closed) ? closed : behind(i.pos.xy);
    }
    int3 from = int3(inside(i.pos.xy - o.by), 0);
    o.depth = depths.Load(from);
    o.back = -o.by;
    if (leads > 0) o.back += motion.Load(from) * motion_scale * leads;
    return o;
}

// --- 4: the picture ---

// Catmull-Rom in five reads, kept within the four pixels around (no rings beside edges).
float4 fine(float2 p) {
    float2 mid = floor(p - 0.5) + 0.5;
    float2 f = p - mid;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 t0 = (mid - 1) / size, t3 = (mid + 2) / size, t12 = (mid + w2 / w12) / size;
    float3 c = 0;
    float sum = 0, w;
    w = w12.x * w0.y;  c += colors.SampleLevel(smooth_clamp, float2(t12.x, t0.y), 0).rgb * w;  sum += w;
    w = w0.x * w12.y;  c += colors.SampleLevel(smooth_clamp, float2(t0.x, t12.y), 0).rgb * w;  sum += w;
    w = w12.x * w12.y; c += colors.SampleLevel(smooth_clamp, t12, 0).rgb * w;                  sum += w;
    w = w3.x * w12.y;  c += colors.SampleLevel(smooth_clamp, float2(t3.x, t12.y), 0).rgb * w;  sum += w;
    w = w12.x * w3.y;  c += colors.SampleLevel(smooth_clamp, float2(t12.x, t3.y), 0).rgb * w;  sum += w;
    float2 at = (mid + 0.5) / size;
    float4 r = colors.GatherRed(smooth_clamp, at);
    float4 g = colors.GatherGreen(smooth_clamp, at);
    float4 b = colors.GatherBlue(smooth_clamp, at);
    float3 lo = float3(min(min(r.x, r.y), min(r.z, r.w)), min(min(g.x, g.y), min(g.z, g.w)),
                       min(min(b.x, b.y), min(b.z, b.w)));
    float3 hi = float3(max(max(r.x, r.y), max(r.z, r.w)), max(max(g.x, g.y), max(g.z, g.w)),
                       max(max(b.x, b.y), max(b.z, b.w)));
    return float4(clamp(c / sum, lo, hi), 1);
}

float4 ps_colors(V i) : SV_Target {
    float2 ratio = size / used;
    float2 p = i.pos.xy / ratio + jitter;
    float2 f = frac(p - 0.5);
    float2 corner = floor(p - 0.5) + 0.5;
    float2 a = places.Load(int3(inside(corner), 0));
    float2 b = places.Load(int3(inside(corner + float2(1, 0)), 0));
    float2 c = places.Load(int3(inside(corner + float2(0, 1)), 0));
    float2 d = places.Load(int3(inside(corner + 1), 0));
    float2 apart = max(abs(a - b), max(abs(a - c), abs(a - d)));
    float2 by = lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
    // At an edge every pixel takes what the nearest of the four around that lands here does. (Looking anew from
    // each pixel, as the points do, took more of the card than all the rest.)
    [branch] if (any(apart >= 0.5)) {
        float2 near_by[4] = { a, b, c, d };
        float4 z;
        float nearest = -1;
        [unroll] for (int n = 0; n < 4; n++) {
            float3 l = move_at(p - near_by[n]);
            z[n] = l.z;
            if (all(abs(l.xy - near_by[n]) < 0.75) && l.z > nearest * 1.02) { nearest = l.z; by = near_by[n]; }
        }
        // (The four are of one thing that stretches, as the road beside a car: between them, as above.)
        bool one = all(apart < 4) && max(max(z.x, z.y), max(z.z, z.w)) <= min(min(z.x, z.y), min(z.z, z.w)) * 1.2;
        if (one) by = lerp(lerp(a, b, f.x), lerp(c, d, f.x), f.y);
        else if (nearest < 0) {
            // (None does: beside a gap. The farthest, never the near thing once more.)
            float least = 1e6;
            [unroll] for (int k = 0; k < 4; k++) {
                if (z[k] < least) { least = z[k]; by = near_by[k]; }
            }
        }
    }
    by *= ratio;
    // (What does not move is the same picture, to the bit.)
    if (all(abs(by) < 0.02)) return colors.Load(int3(i.pos.xy, 0));
    return fine(i.pos.xy - by);
}
