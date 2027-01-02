// (0.5.125) `move_between = true`: the game's last picture as it would look a part of a picture later
// (ahead.rs). Four passes over whole textures: how each point of the depth moves until then, what of that
// lands at each point of the later picture, where each is read in the last one, and that picture. With `whole`,
// three small ones more: the light of this picture, and what moves by itself near each part of it.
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
    float3 up;          // the world's up from this picture's camera (right, up, back)
    float lit;          // 1: shadows go with what throws them (t8 and t9 are of this picture and the one before)
    float whole;        // 1: a wheel that turns goes on as one thing with its car
    float hair;         // 1: so does loose hair
    float2 jitter_before; // the picture's before
    float past;         // what lies behind near things is remembered: 0 not, 1 from this picture on, 2 from before too
    float both_ends;    // 1: what fills a gap is told by what lands at both its ends (`over_the_gap`); 2: beside
                        // what is nearer than the near plane (the car you drive) too
    // (0.5.131) The picture before, for a later picture that lies between the two (`from_older`).
    float2 jitter_older;
    float4 headed[3];   // (2) this picture's camera from the next one's, only the turn of the head
    float older;        // 0: it is not there, 1: it is (t14, t15), 2: these are its own moves (ps_moves)
    float glass;        // (0.5.131) 1: marks on the windows of the car you drive go with it (t15, t16)
    float outlines;     // (0.5.133) 1: the street beside somebody does not go with them (t15)
    float again;        // (0.5.134) 1: what both pictures refused is asked for once more, before it is guessed
    float passing;      // (0.5.134) 1: near things that go by fast are looked for where they come from (t26 to t29)
    float crisp;        // (0.5.135) how sharply the colours are read between pixels (`fine`): 0.5 Catmull-Rom, more: sharper
    float shape;        // (0.5.135) how wide the view is beside that of the picture before (1: alike)
    float grown;        // (0.5.135) the same of this picture (in `moves_older`: of that one) beside the one its motion leads to
    float on_road;      // 1: with `lit`, shadows go over the ground as far as what throws them does (t30 to t33)
    // (0.5.136) 1: those marks are given the depth of the street behind them; more: and it is known which points were such
    // marks some pictures ago (t36), one fewer than this says (2: in the picture before).
    float flat_marks;
    float2 spare;
    float3 my_way;      // (`ps_own`) how far you went along the ground since the picture before (m, this camera's axes)
    float my_shadow;    // 1: with `lit`, your own shadow goes along with you, with `on_road` or without
};
Texture2D<float> depths : register(t0);
Texture2D<float2> motion : register(t1);
Texture2D<float4> colors : register(t2);
Texture2D<float4> moves : register(t3);   // (ps_moves) x, y: the move; z: the depth it is of
Texture2D<float4> places : register(t4);  // (ps_places) as `Placed::by`
Texture2D<float4> landings : register(t5); // (ps_lands) x, y: as `places`; z: its depth, -1: nothing lands
Texture2D<float4> tiles : register(t6);   // (ps_tiles) what moves by itself in each tile
Texture2D<float4> movers : register(t7);  // (ps_movers) the same of all around: its way, its depth; w: 1, 0: none
Texture2D<float4> light : register(t8);   // (ps_light) this picture, small
Texture2D<float4> light_before : register(t9);
// (ps_hidden) Of this picture and the one before, a point a point: what lies farthest there that was ever seen, with
// its depth (-1: not known) and how many pictures ago it was seen.
Texture2D<float4> hidden : register(t10);
Texture2D<float2> hidden_at : register(t11);
Texture2D<float4> hidden_before : register(t12);
Texture2D<float2> hidden_at_before : register(t13);
// (0.5.131) The picture before: its moves until the same moment (ps_moves, as `moves`) and its colours.
Texture2D<float4> moves_older : register(t14);
Texture2D<float4> colors_older : register(t15);
// (0.5.131, ps_cabin) How the car you drive went, two points: how it turned (x, y, z) and whether that is known (w: what
// part of the points agrees, 0: not); its way (m).
Texture2D<float4> cabin : register(t16);
// (0.5.133, ps_marks) Which points go by a mark on its windows: 1 (with `flat_marks` how sure that is, `FOUND_ONCE`); and
// those of the last picture before it that has them.
Texture2D<float> marks : register(t17);
Texture2D<float> marks_before : register(t36);
// (0.5.136, ps_flat) The depth with those marks lying on the street behind them, of this picture and of the one before.
Texture2D<float> flat_depths : register(t37);
Texture2D<float> flat_before : register(t38);
// (0.5.134) In tiles, of the newest picture and of the one before. Two points of each tile that go fast beside what is far,
// the nearest and the fastest (x, y: 0 to 63, -1: none), and how fast (z, points a picture) (ps_fast).
Texture2D<float4> fast : register(t18);
Texture2D<float4> fast_older : register(t19);
// How those go until the moment shown, as `moves`, z -1: not fast (ps_quick); and the least (x, y) and the most (z, w) of
// it in BOX x BOX tiles (ps_boxes).
Texture2D<float4> quick : register(t20);
Texture2D<float4> quick_too : register(t21);
Texture2D<float4> quick_older : register(t22);
Texture2D<float4> quick_older_too : register(t23);
Texture2D<float4> boxes : register(t24);
Texture2D<float4> boxes_older : register(t25);
// What comes to lie on each tile, as `quick`. The nearest, and the nearest that goes another way; then the same of the
// picture before (ps_arrive).
Texture2D<float4> arrives : register(t26);
Texture2D<float4> arrives_too : register(t27);
Texture2D<float4> arrives_older : register(t28);
Texture2D<float4> arrives_older_too : register(t29);
// (ps_ground, ps_around) How far what moves by itself goes over the ground in a picture. Of each tile the sums that tell
// it (`Sums`); then of all around its way (m, `over_ground`) times its depth, and that depth (0: nothing does).
Texture2D<float4> sums_a : register(t30);
Texture2D<float4> sums_b : register(t31);
Texture2D<float4> sums_c : register(t32);
Texture2D<float4> ground : register(t33);
// Which boxes may come to lie on this one: from (x, y) to (z, w); z -1: none (ps_reach). Of the newest and of the one before.
Texture2D<float4> reach : register(t34);
Texture2D<float4> reach_older : register(t35);
SamplerState smooth_clamp : register(s0);

struct V { float4 pos : SV_Position; };
V vs(uint id : SV_VertexID) {
    V o;
    o.pos = float4(id == 1 ? 3.0 : -1.0, id == 2 ? 3.0 : -1.0, 0.0, 1.0);
    return o;
}

// The way from the camera to what is at `at`, 1 m ahead.
float3 ray(float2 at) { return float3(((at / used * 2 - 1) * float2(1, -1) + lens) * extent, -1); }

// Where what lies in the direction `q` is seen, or `at` where that is not ahead.
float2 seen_at(float3 q, float2 at) {
    if (-q.z <= 0.05) return at;
    return (0.5 + float2(0.5, -0.5) * (q.xy / -q.z / extent - lens)) * used;
}
float3 turned_by(float4 rows[3], float3 v) { return float3(dot(rows[0].xyz, v), dot(rows[1].xyz, v), dot(rows[2].xyz, v)); }

// Where the other camera sees what is at `at` with the depth `z`.
float2 seen(float4 rows[3], float2 at, float z) {
    float3 q = turned_by(rows, ray(at));
    q += float3(rows[0].w, rows[1].w, rows[2].w) * (z / near_plane);
    return seen_at(q, at);
}

int2 inside(float2 p) { return int2(clamp(floor(p), 0, used - 1)); }

// --- 0: how the car you drive went ---

// (0.5.131) Bullet holes and cracks in a car's window have the depth of the glass, but the game's motion is wrong for
// them: by about a twelfth of the car's own way, as if they had stood in the street for so long. In recordings 5 to
// 20 points a picture: they ran off with each picture told and jumped back with each new one. Where they really go is
// where the car does, and that is told by all that is near: one thing that turned and went a little beyond the head's
// turn. Found by least squares from a grid of points, those that do not agree (the arms, the wheel, the marks
// themselves) counting ever less.
float3x3 outer(float3 a, float3 b) { return float3x3(a.x * b, a.y * b, a.z * b); }
// (Of a matrix that is the same across its diagonal.)
float3x3 turned_round(float3x3 m) {
    float3 a = cross(m[1], m[2]), b = cross(m[2], m[0]), c = cross(m[0], m[1]);
    return float3x3(a, b, c) / dot(m[0], a);
}

float4 ps_cabin(V i) : SV_Target {
    // (This and `ps_marks` are done once for each of the game's pictures. Eight points side by side, so that not each
    // of them waits for its depth and its motion by itself.)
    static const int2 GRID = int2(24, 16);
    static const int SIDE = 8;
    float3 w = 0, t = 0;
    float n = 0, agree = 0, reach = 8;
    float unit = used.x / (2 * extent.x); // (points to what is 1 aside, 1 m ahead)
    [loop] for (int k = 0; k < 6; k++) {
        float3x3 aa = 0, ab = 0, bb = 0;
        float3 ar = 0, br = 0;
        n = 0;
        agree = 0;
        [loop] for (int first = 0; first < GRID.x * GRID.y; first += SIDE) [unroll] for (int s = 0; s < SIDE; s++) {
            int g = first + s;
            int2 cell = int2(g % GRID.x, g / GRID.x);
            int2 p = inside((float2(cell) + float2(cell.y % 2 == 0 ? 0.25 : 0.75, 0.5)) / GRID * used);
            float z = depths.Load(int3(p, 0));
            float2 m = motion.Load(int3(p, 0)) * motion_scale;
            // (From 0.25 to 1.3 m. What is no number is out too.)
            bool counts = z > near_plane / 1.3 && z < near_plane / 0.25 && all(abs(m) < 4000);
            if (!counts) { z = near_plane; m = 0; }
            float2 at = float2(p) + 0.5 - jitter, to = ray(at + m).xy;
            float3 q = turned_by(turned, ray(at));
            // (Where the view has grown wider or narrower since, `grown`, both as if it had not: else the turn fits nothing.)
            q.x /= grown;
            to.x /= grown;
            float iz = z / near_plane;
            // What the turn `w` and the way `t` have to make up, across and up, and how much each part of them does.
            float3 ax = float3(to.x * q.y, q.z - to.x * q.x, -q.y), bx = float3(iz, 0, to.x * iz);
            float3 ay = float3(to.y * q.y - q.z, -to.y * q.x, q.x), by = float3(0, iz, to.y * iz);
            float2 left = -(q.xy + to * q.z);
            float2 off = (float2(dot(ax, w) + dot(bx, t), dot(ay, w) + dot(by, t)) - left) * unit;
            float much = k == 0 ? 1 : 1 / (1 + dot(off, off) / (reach * reach));
            much = counts ? much * much : 0;
            aa += much * (outer(ax, ax) + outer(ay, ay));
            ab += much * (outer(ax, bx) + outer(ay, by));
            bb += much * (outer(bx, bx) + outer(by, by));
            ar += much * (ax * left.x + ay * left.y);
            br += much * (bx * left.x + by * left.y);
            n += counts ? 1 : 0;
            agree += counts && dot(off, off) < 1 ? 1 : 0;
        }
        if (n < 30) break;
        float3x3 none = float3x3(1, 0, 0, 0, 1, 0, 0, 0, 1) * 1e-5;
        float3x3 a = turned_round(aa + none), c = mul(a, ab);
        t = mul(turned_round(bb + none - mul(transpose(ab), c)), br - mul(transpose(c), ar));
        w = mul(a, ar - mul(ab, t));
        if (k > 0) reach = max(reach * 0.5, 0.5);
    }
    // (At most 20 degrees and half a metre in a picture; written so that what is no number is out.)
    bool known = n >= 30 && agree >= 0.5 * n && dot(w, w) < 0.12 && dot(t, t) < 0.25;
    if (!known) return 0;
    return i.pos.x < 1 ? float4(w, agree / n) : float4(t, 0);
}

// How what is at `at` (depth `z`) went from the picture before if it goes with that car, as the game's motion.
float2 with_cabin(float2 at, float z) {
    float3 q = turned_by(turned, ray(at));
    q.x /= grown;
    q += cross(cabin.Load(int3(0, 0, 0)).xyz, q) + cabin.Load(int3(1, 0, 0)).xyz * (z / near_plane);
    q.x *= grown;
    return seen_at(q, at) - at;
}

// By how much the nine points round `at` look other than they did in the picture before, if they went by `m`.
float looks_other(float2 at, float2 m) {
    float sum = 0;
    [unroll] for (int n = 0; n < 9; n++) {
        float2 p = at + int2(n % 3 - 1, n / 3 - 1);
        float3 d = colors.SampleLevel(smooth_clamp, p / used, 0).rgb - colors_older.SampleLevel(smooth_clamp, (p + m) / used, 0).rgb;
        sum += dot(abs(d), 1.0 / 27);
    }
    return sum;
}

// Whether the point `from` (depth `z`), by which the one at `here` goes, is a mark on a window of that car. Its motion
// is wrong in the one way those are, towards where it would be if it stood in the street; and it looks as it did where
// the car had it. (An arm or the wheel is hardly ever both.)
bool on_glass(int2 from, float2 here, float z) {
    float2 at = float2(from) + 0.5 - jitter, m = motion.Load(int3(from, 0)) * motion_scale;
    float2 went = with_cabin(at, z);
    float2 wrong = m - went, street = seen(before, at, z) - at - went;
    float l = length(wrong);
    float s = dot(wrong, street) / max(dot(street, street), 1);
    bool is = l > 0.75 && l < 4000 && s > 0.02 && s < 0.25 && length(wrong - s * street) <= 0.25 * l + 0.75;
    // (Few get here: the eighteen reads of the colours are for them alone.)
    [branch] if (is) is = looks_other(here, went) + 0.002 < looks_other(here, m);
    return is;
}

// The nearest of the nine points around `p`, its depth, and that of the farthest of them.
int2 nearest(int2 p, out float z, out float least) {
    int2 from = p;
    z = -1;
    least = 1e6;
    [unroll] for (int y = -1; y <= 1; y++) {
        [unroll] for (int x = -1; x <= 1; x++) {
            int2 q = inside(p + int2(x, y));
            float d = depths.Load(int3(q, 0));
            if (d > z) { z = d; from = q; }
            least = min(least, d);
        }
    }
    return from;
}
int2 nearest(int2 p, out float z) {
    float least;
    return nearest(p, z, least);
}

// (0.5.136) How sure it is that a point goes by a mark, as `marks` has it with `flat_marks`: above 0.5 it is one. Found in
// one picture alone it is none yet for the depth (FOUND_ONCE); found again soon after, it is. From then on it stays one for
// some pictures in which nothing says so: what tells it (`on_glass`) hangs on the picture's noise, and a crack that is one
// in every second picture flickers. FADES: what a picture without a sign takes from it.
static const float FOUND_ONCE = 0.4;
static const float FADES = 0.1;

// How sure it was where the car had it in the last picture that has them, less what has faded since. The point `p` goes by
// `from` (depth `z`); `least`: as `nearest`. Where the car goes too slowly for the motion to say anything (`slow`) a mark
// does not fade: else they would all change their depth each time it stops. Faster, its motion must still be about that of
// a mark or of the car. (A hand that comes there goes otherwise. One or two pictures in between may have been left out: the
// car is taken to have gone on alike.)
float kept_on_glass(int2 p, int2 from, float z, float least) {
    float2 at = float2(from) + 0.5 - jitter, m = motion.Load(int3(from, 0)) * motion_scale;
    float2 went = with_cabin(at, z), wrong = m - went, street = seen(before, at, z) - at - went;
    float l = length(wrong), s = dot(wrong, street) / max(dot(street, street), 1), ago = flat_marks - 1;
    // (Written so that a motion that is not a number is out too.)
    bool slow = length(street) < 18 && l < 1.5;
    bool may = slow || (l < 4000 && s > -0.05 && s < 0.35 && length(wrong - s * street) <= 0.5 * l + 1.5);
    float2 was = float2(p) + 0.5 + went * ago;
    if (!may || !(all(was >= 0) && all(was <= used))) return 0;
    float sure = marks_before.Load(int3(inside(was), 0));
    // (The depth's edges go to and fro by a point. Only beside what is far: else a mark would creep over the whole door.)
    if (least < z * 0.5) sure = max(sure, marks_before.Load(int3(inside(float2(from) + 0.5 + went * ago), 0)));
    if (slow && sure > 0.5) return sure;
    float left = sure - FADES * ago;
    return max(left > 0.5 ? left : min(left, 0.3), 0);
}

// (0.5.136) Whether what goes just as the car does, so slowly that its motion cannot say more, looks like a crack in its
// windscreen: as bright and as grey as broken glass, and by itself before the street. In most of eight directions it ends
// at what is far, in the others behind something nearer (the mirror); nowhere does it go on for long, as the mirror, a
// pillar and the dashboard do, nor lead to another part of the car a little farther away, as the steering wheel does.
// (The street is what lies beyond the car too: twice as far as the steering wheel is the dashboard.)
float beyond(float z) { return min(z * 0.5, near_plane / 1.5); }
bool alone_on_glass(int2 from, float z) {
    static const int2 ways[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, -1), int2(1, -1), int2(-1, 1) };
    static const int far[10] = { 2, 3, 5, 8, 12, 17, 24, 33, 45, 60 };
    float2 at = float2(from) + 0.5 - jitter;
    float3 c = colors.Load(int3(clamp(at * size / used, 0, size - 1), 0)).rgb;
    float most = max(c.r, max(c.g, c.b)), least = min(c.r, min(c.g, c.b));
    if (most < 0.35 || most - least > 0.3 * most) return false;
    float2 went = with_cabin(at, z), street = seen(before, at, z) - at - went;
    if (!(length(street) < 18 && length(motion.Load(int3(from, 0)) * motion_scale - went) < 0.25)) return false;
    int found = 0;
    [loop] for (int w = 0; w < 8; w++) {
        bool ends = false;
        [loop] for (int n = 0; n < 10 && !ends; n++) {
            float d = depths.Load(int3(inside(from + ways[w] * far[n]), 0));
            if (d < beyond(z)) { found += 1; ends = true; }
            else if (d > z * 1.15) ends = true;
            else if (d < z * 0.8) return false;
        }
        if (!ends) return false;
    }
    return found >= 5;
}

// (0.5.133) Which points go by such a mark. What says so is all of the game's picture, not of the moment shown: once
// for each of them, where it was looked for anew in each picture shown.
float4 ps_marks(V i) : SV_Target {
    // (Where it is not known how the car went in this picture, it is taken to have gone as the view did: what was a mark
    // is not lost for that.)
    bool known = cabin.Load(int3(0, 0, 0)).w > 0;
    float sure = 0;
    [branch] if (known || flat_marks > 1.5) {
        int2 p = int2(i.pos.xy);
        float z, least;
        int2 from = nearest(p, z, least);
        [branch] if (z > near_plane / 1.3 && z < near_plane / 0.3) {
            [branch] if (flat_marks > 1.5) sure = kept_on_glass(p, from, z, least);
            bool mark = false;
            [branch] if (known) {
                mark = on_glass(from, float2(p) + 0.5 - jitter, z);
                [branch] if (!mark && flat_marks > 0 && sure <= 0.5) mark = alone_on_glass(from, z);
            }
            if (mark) sure = flat_marks > 1.5 && sure <= 0 ? FOUND_ONCE : 1;
        }
    }
    return sure;
}

// How many of the eight points round `p`, `by` away, are such marks.
int marks_round(int2 p, int by) {
    static const int2 ring[8] = { int2(4, 0), int2(-4, 0), int2(0, 4), int2(0, -4), int2(3, 3), int2(-3, -3), int2(3, -3), int2(-3, 3) };
    int count = 0;
    [unroll] for (int n = 0; n < 8; n++) count += marks.Load(int3(inside(p + ring[n] * by), 0)) > 0.5 ? 1 : 0;
    return count;
}

// (0.5.136) The depth, where such a mark is that of the street behind it: of the nearest points that are far, in eight
// directions, the nearer the more. What is no mark but has them all round it is one too (some spots in a crack do not
// look like it), and so is a small thing by itself close to them (its splinters).
// A crack ends where the street begins. What goes on beside the mark as a near thing that is none is that thing (the rim
// of the steering wheel as it is turned, a light on the dashboard), and keeps its own depth: a direction that leads over
// more than two places of that (one more from a spot that is no mark) does not count, and most of them must.
// A window crazed all over has no point that is far: where there are only marks 45 points far in four directions or more,
// the street is taken to be STREET metres away, for the whole pane alike. (With 17 points in three a spot on the rim of the
// steering wheel was such a window.)
// What lay on the street in the picture before stays there with fewer such directions, and its depth goes over to the new
// one by STREET_NEW of the way: which points are the nearest far ones changes with every picture.
static const float STREET = 12;
static const float STREET_NEW = 0.35;
float flat_at(int2 p) {
    static const int2 ways[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, -1), int2(1, -1), int2(-1, 1) };
    static const int far[10] = { 2, 3, 5, 8, 12, 17, 24, 33, 45, 60 };
    float z = depths.Load(int3(p, 0));
    if (!(z > near_plane / 1.3 && z < near_plane / 0.3)) return z;
    int most = 10, need = 5, others = 2;
    [branch] if (marks.Load(int3(p, 0)) < 0.5) {
        others = 3;
        [branch] if (marks_round(p, 1) < 5) {
            if (marks_round(p, 2) + marks_round(p, 3) < 2) return z;
            // (All of these five places may be of the splinter.)
            most = others = 5;
            need = 7;
        }
    }
    float old = z;
    [branch] if (flat_marks > 1.5 && most > 5) {
        float2 was = float2(p) + 0.5 + with_cabin(float2(p) + 0.5 - jitter, z) * (flat_marks - 1);
        if (all(was >= 0) && all(was <= used)) old = flat_before.Load(int3(inside(was), 0));
    }
    bool stays = old > 0 && old < beyond(z);
    if (stays) { need = 3; others += 2; }
    float sum = 0, all_of = 0;
    int found = 0, wide = 0, nearer = 0;
    [loop] for (int w = 0; w < 8; w++) {
        int over = 0;
        [loop] for (int n = 0; n < most; n++) {
            int3 q = int3(inside(p + ways[w] * far[n]), 0);
            float d = depths.Load(q);
            if (d < beyond(z)) {
                float much = 1.0 / (far[n] * far[n]);
                sum += d * much;
                all_of += much;
                found += 1;
                break;
            }
            if (d > z * 1.15) { nearer += 1; break; }
            if (marks.Load(q) < 0.5) over += 1;
            if (over > others) break;
            if (n == 8 && over <= 1) wide += 1;
        }
    }
    // (Behind the mirror nobody can tell.)
    bool some = found + min(nearer, 2) >= need && found > (stays ? 1 : 2);
    if (!some && wide < 4) return z;
    float street = some ? sum / all_of : near_plane / STREET;
    return stays ? lerp(old, street, STREET_NEW) : street;
}

// And the motion of that street, for all that follows the depth from picture to picture (`stereo_steady`): a point with
// the street's depth and the glass's motion looks like a thing that goes by itself before it, beside which only half as
// much is held still; and as both are equally near, whose motion counted there changed from point to point.
struct Flat {
    float depth : SV_Target0;
    float2 went : SV_Target1;
};
Flat ps_flat(V i) {
    Flat o;
    int2 p = int2(i.pos.xy);
    o.depth = flat_at(p);
    o.went = motion.Load(int3(p, 0));
    float2 at = float2(p) + 0.5 - jitter;
    // (What is made flat is always much farther than it was.)
    [branch] if (o.depth < depths.Load(int3(p, 0)) * 0.5) o.went = (seen(before, at, o.depth) - at) / motion_scale;
    return o;
}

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

float bright(float2 at) {
    return dot(colors.Load(int3(clamp(at * size / used, 0, size - 1), 0)).rgb, float3(0.3, 0.6, 0.1));
}

// The depth has lines on a car's glass, nearer than 1.3 m and a point or two wide, which are not seen in the
// colours: what is seen there is the street behind, and it must not go with the car. (A wiper is as thin, but
// is seen: darker than both sides. With `glass` so is what is brighter than both, a thin crack.)
bool unseen_line(int2 p, float z) {
    static const int2 across[4] = { int2(2, 0), int2(0, 2), int2(2, 2), int2(2, -2) };
    float2 at = float2(p) + 0.5 - jitter;
    bool is = false;
    [unroll] for (int n = 0; n < 4; n++) {
        int2 a = across[n];
        [branch] if (!is && depths.Load(int3(inside(p - a), 0)) < z * 0.7
                         && depths.Load(int3(inside(p + a), 0)) < z * 0.7)
        {
            float here = bright(at), one = bright(at - a), other = bright(at + a);
            is = here >= min(one, other) - 0.04 && (glass <= 0 || here <= max(one, other) + 0.04);
        }
    }
    return is;
}

// The way `went` of the point `from` (depth `z`), or, where the points of the thing around it go all ways, that of
// all of them together. Each strand of loose hair has a way of its own, by up to 5 points from that of the next:
// moved on by those the hair breaks up at its edge, and what is behind shows in the cracks.
float2 together(int2 from, float z, float2 went) {
    static const int2 ring[8] = {
        int2(4, 0), int2(-4, 0), int2(0, 4), int2(0, -4), int2(6, 6), int2(-6, 6), int2(6, -6), int2(-6, -6)
    };
    float3 sum = float3(went, 1);
    float spread = 0;
    [unroll] for (int n = 0; n < 8; n++) {
        int2 q = inside(from + ring[n]);
        float d = depths.Load(int3(q, 0));
        float2 at = float2(q) + 0.5 - jitter, m = motion.Load(int3(q, 0)) * motion_scale;
        if (d < z * 0.85 || d > z * 1.18 || !all(abs(m) < 4000)) continue;
        float2 w = seen(turned, at, 0) - at - m;
        spread = max(spread, length(w - went));
        sum += float3(w, 1);
    }
    return lerp(went, sum.xy / sum.z, smoothstep(0.75, 1.5, spread));
}

// By how much the point `at` looks other than it did in the picture before, if it went by `m`. (One read: the nine of
// `looks_other` reach over the edge that this is to tell.)
float other_at(float2 at, float2 m) {
    if (!all(abs(m) < 4000)) return 1e6;
    float3 d = colors.SampleLevel(smooth_clamp, at / used, 0).rgb - colors_older.SampleLevel(smooth_clamp, (at + m) / used, 0).rgb;
    return dot(abs(d), 1.0 / 3);
}

static const float MOVE_MOST = 2000; // (points: more than the picture is wide, so that nothing held back to it lands by mistake)
// Of the nearest thing among the nine points around: the soft edge of a thing in the colours is a pixel or two
// wide, and goes with it.
float4 ps_moves(V i) : SV_Target {
    int2 p = int2(i.pos.xy);
    float z;
    int2 from = nearest(p, z);
    // (`outlines`) But the nine reach up to three pixels out into the street, and that much of it went along with
    // somebody: an aura, as the street slides by behind them. So a point whose own depth is another's goes with the near
    // thing only where it looks as it did beside that thing in the picture before; else by its own. For the picture
    // before itself (`older` 2) there is none to ask: by its own. (Not the cabin and the hands: nearer than 1.3 m.)
    float itself = depths.Load(int3(inside(p), 0));
    [branch] if (outlines > 0 && z > itself * 1.1 && z < near_plane / 1.3) {
        bool goes_along = false;
        [branch] if (older < 1.5) {
            float2 here = float2(p) + 0.5 - jitter;
            goes_along = other_at(here, motion.Load(int3(from, 0)) * motion_scale)
                         < other_at(here, motion.Load(int3(inside(p), 0)) * motion_scale);
        }
        [flatten] if (!goes_along) { z = itself; from = inside(p); }
    }
    bool mark = false;
    // (One found in this picture alone goes with the car too: `FOUND_ONCE`.)
    [branch] if (glass > 0) mark = marks.Load(int3(p, 0)) > 0.35;
    [branch] if (!mark && z > near_plane / 1.3 && unseen_line(from, z)) {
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
    [branch] if (mark) m = with_cabin(at, z);
    float2 as_still = seen(later, at, z) - at;
    // (Written so that a motion that is not a number is out too.)
    bool known = all(abs(m) < 4000);
    // What does not move by itself is where the two cameras say. It goes where the later camera sees it.
    // (0.5.136) The game's motion is in numbers of 11 bits: what goes by 500 points a picture is told to a quarter of a
    // point, and in recordings at 200 km/h a third of the points of a wall beside the car were taken for things that
    // move by themselves. (Of what stands still 90 in 100 are off by less than 0.06 % of the way.)
    float off = known ? max(length(seen(before, at, z) - at - m) - 0.001 * length(m), 0) : 0;
    float own = mark ? 1 : smoothstep(0.15, 0.35, off);
    // The rest goes on as it went, the turn of the head apart (the headset does that); near things not, with
    // `held`: the arms, what is in them and the car round the player.
    float2 went = known ? seen(turned, at, 0) - at - m : 0;
    // (Not the cabin, nor far leaves, which went on worse by it.)
    float loose = smoothstep(near_plane / 8, near_plane / 6, z) * (1 - smoothstep(near_plane / 1.6, near_plane / 1.3, z));
    [branch] if (hair > 0 && own > 0.01 && loose > 0) went = lerp(went, together(from, z, went), loose);
    // (`m` leads to a place in the picture before. In this one's width that way is so much shorter. Else all that goes by
    // itself was moved to a wrong place in each picture in which the view had grown wider or narrower.)
    went.x /= grown;
    float stays = held > 0 ? smoothstep(near_plane / (held * 1.3), near_plane / held, z) : 0;
    float2 goes = tamed(went) * part * (1 - stays);
    // (Of the picture before: the head has turned since, and what is shown is turned as the newest one.)
    [branch] if (older > 1.5) goes = seen(headed, at + goes, 0) - at;
    float2 move = lerp(as_still, goes, own);
    // (The halves of the texture are an eighth of a point apart there.)
    // (Nor is the motion to be read again where it is a mark on the glass: 2.)
    return float4(clamp(move, -MOVE_MOST, MOVE_MOST), z, mark ? 2 : own);
}

// --- 1b: what moves by itself, in tiles ---

// A car's shadow lies on the road, whose own motion is none: the car went on and its shadow stayed, a dark
// strip behind it and none before it, until the next picture. The game says nothing of shadows, but its two last
// pictures show them: where the light on the ground has come along with a thing near by, it goes on with it.

static const int TILE = 16;
static const float FAR_M = 2.5; // (Nearer: the hands and the cabin.)

// Of 16 points in the tile those that move by themselves: the sum of their ways (the turn of the head apart) and
// depths, and how many.
float4 ps_tiles(V i) : SV_Target {
    int2 first = int2(i.pos.xy) * TILE + 2;
    float4 sum = 0;
    [loop] for (int n = 0; n < 16; n++) {
        int2 p = first + int2(n % 4, n / 4) * 4;
        float4 m = moves.Load(int3(p, 0));
        if (any(p >= int2(used)) || m.w <= 0.5 || m.z >= near_plane / FAR_M) continue;
        float2 at = float2(p) + 0.5 - jitter;
        float2 went = seen(turned, at, 0) - at - motion.Load(int3(p, 0)) * motion_scale;
        went.x /= grown;
        float l = length(went);
        if (l > 1 && l < 4000) sum += float4(went, m.z, 1);
    }
    return sum / 16;
}

// The same around each tile, the nearer the more. (A wheel's parts go all ways: together they go as the car.)
float4 ps_movers(V i) : SV_Target {
    static const int REACH = 10;
    int2 p = int2(i.pos.xy), all_of = int2(ceil(used / TILE));
    float4 sum = 0;
    [loop] for (int y = -REACH; y <= REACH; y++) {
        [loop] for (int x = -REACH; x <= REACH; x++) {
            int2 q = p + int2(x, y);
            float d = x * x + y * y;
            if (d > REACH * REACH + 1 || any(q < 0) || any(q >= all_of)) continue;
            sum += tiles.Load(int3(q, 0)) * exp(-d / 5.3);
        }
    }
    return sum.w > 1e-10 ? float4(sum.xyz / sum.w, 1) : 0;
}

// What moves by itself near the point `p`: its way in a picture, its depth; w: 1, less at the end of its reach, 0:
// nothing does.
float4 mover_at(float2 p) {
    float w, h;
    movers.GetDimensions(w, h);
    // (Not beyond the tiles in use.)
    float2 at = clamp(p / TILE, 0.5, ceil(used / TILE) - 0.5);
    float4 m = movers.SampleLevel(smooth_clamp, at / float2(w, h), 0);
    return m.w < 0.05 ? 0 : float4(m.xyz / m.w, m.w);
}

// A car's way in points is another at each of its parts, and another again on the road under it, and where the head
// goes along with the car there is hardly any: a shadow was found by it in few places. Over the ground the whole car has
// one way in metres, and so has its shadow. (In a recording, behind a lorry on the motorway, the edge of its shadow stood
// 3 to 4 pixels from its place in the pictures between, and by this less than 1.)

// Right and ahead along the ground, and up.
float3x3 along_ground() {
    float3 right = normalize(cross(float3(0, 0, -1), up));
    return float3x3(right, cross(up, right), up);
}
float3 over_ground(float3 way) { return mul(way, along_ground()); }
float3 to_before(float3 x) { return turned_by(before, x) + float3(before[0].w, before[1].w, before[2].w); }

// The way (m) and the depth of what moves by itself near the point `p`; w: 0, nothing does.
float4 ground_at(float2 p) {
    float w, h;
    ground.GetDimensions(w, h);
    float4 m = ground.SampleLevel(smooth_clamp, clamp(p / TILE, 0.5, ceil(used / TILE) - 0.5) / float2(w, h), 0);
    return m.w > 1e-7 ? float4(m.xyz / m.w, m.w) : 0;
}

// Least squares for the way in metres, three unknowns, each point telling two things of it: where it went to the side and
// up or down in the picture. `aa`: a matrix the same across its diagonal (11, 12, 13, 22), then `b` 23, 33; its right side;
// the depth and how much all of that counts.
struct Sums {
    float4 a : SV_Target0; // 11, 12, 13, 22
    float4 b : SV_Target1; // 23, 33, right side 1, 2
    float4 c : SV_Target2; // right side 3, depth, how much
};

// The one of the nine points around `p` that `moves` is of there, by its depth: where it is, where it went, its depth.
bool moved_point(int2 p, inout float z, out float2 at, out float2 went) {
    int2 from = p;
    float least = 1e6, is = z;
    [loop] for (int n = 0; n < 9; n++) {
        int2 q = inside(p + int2(n % 3 - 1, n / 3 - 1));
        float d = depths.Load(int3(q, 0));
        if (abs(d - z) < least) { least = abs(d - z); from = q; is = d; }
    }
    at = float2(from) + 0.5 - jitter;
    went = motion.Load(int3(from, 0)) * motion_scale;
    bool same = least < z * 0.01 && all(abs(went) < 4000);
    z = is;
    return same;
}

// Of 16 points in the tile. `again`: what goes otherwise than all around (a wheel's parts) counts little.
Sums told_ground(int2 tile, bool again) {
    int2 first = tile * TILE + 2;
    float3x3 along = along_ground();
    // (The three as the camera before saw them, a column each.)
    float3 r = turned_by(before, along[0]), a = turned_by(before, along[1]), u = turned_by(before, along[2]);
    float3 xs = float3(r.x, a.x, u.x), ys = float3(r.y, a.y, u.y), zs = float3(r.z, a.z, u.z);
    Sums o = (Sums)0;
    [loop] for (int n = 0; n < 16; n++) {
        int2 p = first + int2(n % 4, n / 4) * 4;
        float4 m = moves.Load(int3(p, 0));
        if (any(p >= int2(used)) || m.w <= 0.5 || m.z >= near_plane / FAR_M || m.z <= 1e-7) continue;
        float2 at, went;
        if (!moved_point(p, m.z, at, went)) continue;
        float3 x = ray(at) * (near_plane / m.z), y = to_before(x);
        float2 to = ray(at + went).xy;
        float one = 1 / max(-y.z, 0.5), counts = 1;
        if (again) {
            float4 all_of = ground_at(float2(p) + 0.5);
            if (all_of.w > 0) {
                float2 off = seen_at(to_before(x - over_ground(all_of.xyz)), at) - at - went;
                float by = 1 + dot(off, off) / (0.15 * 0.15);
                counts = 1 / (by * by);
            }
        }
        // (to.x = (y - way).x / -(y - way).z, and the same of y.)
        float3 g = (xs + to.x * zs) * one, h = (ys + to.y * zs) * one;
        float2 is = (y.xy + to * y.z) * one;
        o.a += counts * float4(g.x * g.xyz + h.x * h.xyz, g.y * g.y + h.y * h.y);
        o.b += counts * float4(g.y * g.z + h.y * h.z, g.z * g.z + h.z * h.z, g.xy * is.x + h.xy * is.y);
        o.c += counts * float4(g.z * is.x + h.z * is.y, m.z, 1, 0);
    }
    return o;
}
Sums ps_ground(V i) { return told_ground(int2(i.pos.xy), false); }
Sums ps_ground_again(V i) { return told_ground(int2(i.pos.xy), true); }

// The same around each tile, as `ps_movers`, and what comes of it.
float4 around(int2 p) {
    static const int REACH = 10;
    int2 all_of = int2(ceil(used / TILE));
    float4 a = 0, b = 0, c = 0;
    [loop] for (int y = -REACH; y <= REACH; y++) {
        [loop] for (int x = -REACH; x <= REACH; x++) {
            int2 q = p + int2(x, y);
            float d = x * x + y * y;
            if (d > REACH * REACH + 1 || any(q < 0) || any(q >= all_of)) continue;
            float by = exp(-d / 5.3);
            float4 last = sums_c.Load(int3(q, 0));
            if (last.z <= 0) continue;
            a += sums_a.Load(int3(q, 0)) * by;
            b += sums_b.Load(int3(q, 0)) * by;
            c += last * by;
        }
    }
    if (c.z <= 1e-10) return 0;
    a /= c.z;
    b /= c.z;
    c /= c.z;
    // (A little towards no way up or down.)
    float3x3 m = float3x3(a.x, a.y, a.z, a.y, a.w, b.x, a.z, b.x, b.y + 2e-4 * a.x);
    float3 of = cross(m[1], m[2]);
    float det = dot(m[0], of);
    if (!(det > 1e-7 * m[0].x * m[2].z * m[0].x)) return 0;
    float3 way = (of * b.z + cross(m[2], m[0]) * b.w + cross(m[0], m[1]) * c.x) / det;
    return length(way) < 4 ? float4(way * c.y, c.y) : 0;
}
float4 ps_around(V i) : SV_Target { return around(int2(i.pos.xy)); }

float3 spot(float2 p, float z);
float3 lit_at(Texture2D<float4> of, float2 at);
float differ(float3 a, float3 b);
bool flat(int2 q, out float3 here);

// Whether the picture before shows at its point `then` what is at the depth `there`, and nothing nearer close by. (Asked
// where that picture is there, `older`.)
bool was_seen(float2 then, float there) {
    if (any(then < 2) || any(then > used - 2)) return false;
    int2 f = inside(then + jitter_older);
    bool is = true;
    [unroll] for (int n = 0; n < 5; n++) {
        float z = moves_older.Load(int3(inside(f + int2(n == 1 ? 2 : n == 2 ? -2 : 0, n == 3 ? 2 : n == 4 ? -2 : 0)), 0)).z;
        is = is && abs(z - there) <= there * 0.1;
    }
    return is;
}
float depth_then(float3 x) { return near_plane / max(-to_before(x).z, 0.05); }

// How much darker the one is than the other, in parts of the lighter: in a shadow 0.5 and more, while the grain of gravel,
// which is never the same in two pictures, makes up to about 0.2.
float darker(float3 a, float3 b) {
    float x = dot(a, 1.0 / 3), y = dot(b, 1.0 / 3);
    return abs(x - y) / max(max(x, y), 0.02);
}

// (`my_shadow`) What throws your own shadow is not in the picture: it stayed on the road in each picture between, and
// jumped after you with the next. It goes over the ground as you do: in recordings of a walk its arms and
// shoulders did, and the hair, the hips and the legs went a little another way. So in each
// tile in which the light on the ground changed, the ways near yours are tried, and the one by which the picture before
// shows the same light is taken. And what goes by itself near by, if its way fits better: a car's shadow beside yours.
// In tiles without such a change, or where no way fits it, there is nothing to go along. (Nor up or down: by this
// `goes_on_road` knows your own.)
static const float BELOW_M = 0.9; // (The ground is this far below your eyes and more; a car's bonnet, full of reflections, is not.)
float4 ps_own(V i) : SV_Target {
    static const int SIDE = 6, STEPS = 3, WIDE = 2 * STEPS + 1;
    float4 other = 0;
    [branch] if (on_road > 0) other = around(int2(i.pos.xy));
    // (As `goes_on_road` has it without `my_shadow`.)
    if (length(other.xyz) < 0.03 * other.w) other = 0;
    int2 first = int2(i.pos.xy) * TILE + TILE / 2 - 15;
    float3 is[SIDE * SIDE], then[SIDE * SIDE];
    float depth = 0, all_of = 0, stays = 0;
    int n = 0;
    [loop] for (int k = 0; k < SIDE * SIDE; k++) {
        int2 q = inside(first + int2(k % SIDE, k / SIDE) * 6);
        float z = depths.Load(int3(q, 0));
        // (Your hands throw it, they do not bear it.)
        if (moves.Load(int3(q, 0)).w > 0.5 || z <= 1e-7 || z > near_plane / 0.8) continue;
        depth += z;
        all_of += 1;
        float2 p = float2(q) + 0.5;
        float3 before_it = to_before(spot(p, z)), now = lit_at(light, p - jitter);
        float off = differ(now, lit_at(light_before, seen_at(before_it, p - jitter)));
        if (off < 0.05 || darker(now, lit_at(light_before, seen_at(before_it, p - jitter))) < 0.25) continue;
        // (What comes out from behind something, or into the picture, was no darker for that; and the ground only.)
        float3 here;
        if (!flat(q, here) || dot(here, up) > -BELOW_M || (older > 0.5 && !was_seen(seen_at(before_it, -9), depth_then(spot(p, z))))) continue;
        stays += off;
        is[n] = now;
        then[n] = before_it;
        n++;
    }
    if (n == 0) return other;
    depth /= all_of;
    float3 mine = mul(along_ground(), my_way), best = mine;
    float by_step = clamp(length(mine) * 0.2, 0.007, 0.015), least = 1e6, left = 0;
    bool others = false;
    [loop] for (int c = other.w > 0 ? -1 : 0; c < WIDE * WIDE; c++) {
        float2 aside = float2(c % WIDE - STEPS, c / WIDE - STEPS);
        float3 way = c < 0 ? other.xyz / other.w : mine + float3(aside * by_step, 0);
        float3 went = turned_by(before, over_ground(way));
        float sum = 0;
        [loop] for (int m = 0; m < n; m++) sum += differ(is[m], lit_at(light_before, seen_at(then[m] - went, 0)));
        // (Your own way where others are hardly better.)
        float off = sum / (n + 1) + (c < 0 ? -0.01 : 0.002 * length(aside));
        if (off < least) { least = off; best = way; others = c < 0; left = sum; }
    }
    return others || left > 0.9 * stays ? other : float4(best * depth, depth);
}

// The picture at a quarter of its size: the light on a thing more than its grain.
float4 ps_light(V i) : SV_Target {
    float2 at = i.pos.xy * 4 / size, one = 1 / size;
    return (colors.SampleLevel(smooth_clamp, at - one, 0) + colors.SampleLevel(smooth_clamp, at + one, 0)
            + colors.SampleLevel(smooth_clamp, at + float2(one.x, -one.y), 0)
            + colors.SampleLevel(smooth_clamp, at + float2(-one.x, one.y), 0)) / 4;
}

// --- 1c: what lies behind near things ---

// Where the camera turns round somebody, what comes out from behind them is not in the last picture: there it was
// made of what is beside it, a smear as wide as they had gone, with their old outline round it. But the street was seen
// some pictures ago, before they came in front of it. So of each place the farthest that was seen is kept, and goes
// on with the camera from picture to picture as what stands still.

// What is kept at the point `p`, between those of its points that are known.
float3 recalled(Texture2D<float4> of, Texture2D<float2> at, float2 p) {
    float2 c = floor(p - 0.5), f = p - 0.5 - c;
    float4 x = float4(f.x * (-0.5 + f.x * (1 - 0.5 * f.x)), 1 + f.x * f.x * (-2.5 + 1.5 * f.x),
                      f.x * (0.5 + f.x * (2 - 1.5 * f.x)), f.x * f.x * (-0.5 + 0.5 * f.x));
    float4 y = float4(f.y * (-0.5 + f.y * (1 - 0.5 * f.y)), 1 + f.y * f.y * (-2.5 + 1.5 * f.y),
                      f.y * (0.5 + f.y * (2 - 1.5 * f.y)), f.y * f.y * (-0.5 + 0.5 * f.y));
    float3 sharp = 0, lo = 1e6, hi = -1e6;
    float4 plain = 0;
    bool all_known = true;
    [loop] for (int n = 0; n < 16; n++) {
        int2 o = int2(n % 4, n / 4);
        int3 q = int3(inside(c + o - 1), 0);
        bool known = at.Load(q).x >= 0;
        all_known = all_known && known;
        float3 v = of.Load(q).rgb;
        sharp += v * (x[o.x] * y[o.y]);
        if (known && all(o >= 1) && all(o <= 2)) {
            float2 w = o == 1 ? 1 - f : f;
            plain += float4(v, 1) * (w.x * w.y + 1e-5);
            lo = min(lo, v);
            hi = max(hi, v);
        }
    }
    return all_known ? clamp(sharp, lo, hi) : plain.rgb / max(plain.w, 1e-6);
}

// Farther than this (m) one thing does not come out from behind another: leaves before the sky. (With `both_ends`.
// Nothing in a tree was kept, as there is something nearer beside every point.)
static const float FAR_ALIKE_M = 15;
float far_alike(float z) { return both_ends > 0 ? max(z, near_plane / FAR_ALIKE_M) : z; }

struct Hidden {
    float4 color : SV_Target0;
    float2 at : SV_Target1;
};
Hidden ps_hidden(V i) {
    static const int2 ring[8] = {
        int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, 1), int2(1, -1), int2(-1, -1)
    };
    Hidden o;
    o.color = 0;
    o.at = float2(-1, 0);
    int2 p = int2(i.pos.xy);
    float2 at = float2(p) + 0.5 - jitter;
    float here = depths.Load(int3(p, 0)), nearest = here, level = far_alike(here);
    // (Beside a near thing the colours have some of it.)
    [unroll] for (int n = 0; n < 8; n++) {
        nearest = max(nearest, depths.Load(int3(inside(p + ring[n]), 0)));
        nearest = max(nearest, depths.Load(int3(inside(p + ring[n] * (n < 4 ? 3 : 2)), 0)));
    }
    bool clean = nearest <= level * 1.2 + 1e-7 && moves.Load(int3(p, 0)).w < 0.5;
    [branch] if (past > 1.5) {
        // What was kept and is at this place now. Its depth is not known before: from far away on nearer.
        float3 v = ray(at);
        float z = 0, along = max(-dot(before[2].xyz, v), 0.05);
        float2 t = 0, last = -1e6, kept = -1;
        bool there = false;
        [loop] for (int k = 0; k < 6; k++) {
            t = seen(before, at, z);
            there = all(abs(t - last) < 1);
            last = t;
            kept = hidden_at_before.Load(int3(inside(t + jitter_before), 0));
            if (k < 5 && kept.x >= 0)
                z = near_plane / max((near_plane / max(kept.x, 1e-9) + before[2].w) / along, near_plane);
        }
        float2 q = t + jitter_before;
        if (there && all(q > 1) && all(q < used - 1) && kept.x >= 0 && kept.y < 14 && (far_alike(z) < level * 0.85 || !clean)) {
            o.color = float4(recalled(hidden_before, hidden_at_before, q), 1);
            o.at = float2(z, kept.y + 1);
            return o;
        }
    }
    if (clean) {
        o.color = float4(colors.SampleLevel(smooth_clamp, at / used, 0).rgb, 1);
        o.at = float2(here, 0);
    }
    return o;
}

// Whether the street goes from behind the thing (its `moves`), not the thing from before the street. Beside a car that
// passes what is kept is not what comes out: its shadow lies there now. (Nor beside what is nearer than 1 m, the hands
// and the cabin: in recordings that flickered more by it.)
bool street_goes(float2 street, float4 thing) {
    return thing.z < near_plane && (thing.w <= 0.5 || length(street) > length(thing.xy) + 1);
}

// --- 2: what lands at a point of the later picture ---

float3 move_in(Texture2D<float4> of, float2 p) { return of.Load(int3(inside(p), 0)).xyz; }
float3 move_at(float2 p) { return move_in(moves, p); }

// The moves between the four points around `p`; whether they are of one thing. (`of`: as `moves`.)
bool between(Texture2D<float4> of, float2 p, out float2 move) {
    float2 c = floor(p - 0.5) + 0.5;
    float2 f = p - c;
    float3 a = move_in(of, c), b = move_in(of, c + float2(1, 0));
    float3 d = move_in(of, c + float2(0, 1)), e = move_in(of, c + 1);
    move = lerp(lerp(a.xy, b.xy, f.x), lerp(d.xy, e.xy, f.x), f.y);
    float2 apart = max(abs(a.xy - b.xy), max(abs(a.xy - d.xy), abs(a.xy - e.xy)));
    float near_one = max(max(a.z, b.z), max(d.z, e.z)), far_one = min(min(a.z, b.z), min(d.z, e.z));
    return near_one <= far_one * 1.2 && all(apart <= 4);
}

// A lamp post 3 m from a car's side window goes 170 points from one picture to the next. `lands` finds what goes so fast
// only where it looks as far to the side as that, and the post was in the game's pictures and not in those between. So
// for each tile it is told what comes to lie there.
static const float FAST = 6;   // (points a picture beside what is far; slower things it finds itself)
static const float REACH = 24; // (points until the moment shown: so far its looks lie close enough)
static const int BOX = 4;
// (Told for LANDING x LANDING tiles together, and of what comes so near their middle, in points: each tile of a wall
// that stretches fourfold lands on four, and what has nothing to begin with was left open.)
static const int LANDING = 2;
static const float NEAR_BY = 40;

// Once for each of the game's pictures.
float4 ps_fast(V i) : SV_Target {
    float4 o = float4(-1, -1, 0, 0);
    int2 first = int2(i.pos.xy) * TILE;
    float nearest_one = 0;
    // (Every other point each way: what is a single point wide is no post.)
    [loop] for (int n = 0; n < TILE * TILE / 4; n++) {
        int2 p = first + int2(n % (TILE / 2), n / (TILE / 2)) * 2;
        if (any(p >= int2(used))) continue;
        float z = depths.Load(int3(p, 0));
        float2 at = float2(p) + 0.5 - jitter;
        float2 m = motion.Load(int3(p, 0)) * motion_scale;
        if (z <= 0 || !all(abs(m) < 4000)) continue;
        // (The turn of the head apart: all goes alike by it.)
        float2 went = seen(turned, at, 0) - at - m;
        went.x /= grown;
        float l = length(went);
        if (l <= FAST) continue;
        if (z > nearest_one) { nearest_one = z; o.x = n; }
        if (l > o.z) { o.z = l; o.y = n; }
    }
    return o;
}

struct Pairs {
    float4 one : SV_Target0; // x, y: the move; z: its depth, -1: there is none
    float4 two : SV_Target1;
    float4 older_one : SV_Target2;
    float4 older_two : SV_Target3;
};
static const float4 NONE = float4(0, 0, -1, 0);

float4 of_point(Texture2D<float4> of, int2 tile, float n) {
    float4 m = of.Load(int3(tile * TILE + int2(int(n) % (TILE / 2), int(n) / (TILE / 2)) * 2, 0));
    return m.z > 0 ? float4(m.xyz, 0) : NONE;
}
Pairs ps_quick(V i) {
    Pairs o;
    o.one = o.two = o.older_one = o.older_two = NONE;
    int2 tile = int2(i.pos.xy);
    float3 t = fast.Load(int3(tile, 0)).xyz;
    [branch] if (t.z * abs(part) > REACH) {
        o.one = of_point(moves, tile, t.x);
        o.two = of_point(moves, tile, t.y);
    }
    [branch] if (older > 0.5) {
        t = fast_older.Load(int3(tile, 0)).xyz;
        [branch] if (t.z * (1 + part) > REACH) {
            o.older_one = of_point(moves_older, tile, t.x);
            o.older_two = of_point(moves_older, tile, t.y);
        }
    }
    return o;
}

struct Two {
    float4 now : SV_Target0;
    float4 before : SV_Target1;
};
static const float4 EMPTY = float4(1e4, 1e4, -1e4, -1e4);
float4 box_of(Texture2D<float4> one, Texture2D<float4> two, int2 first) {
    float4 box = EMPTY;
    [loop] for (int n = 0; n < BOX * BOX; n++) {
        int3 q = int3(first + int2(n % BOX, n / BOX), 0);
        // (Past the last tile nothing was ever drawn.)
        if (any(q.xy >= int2(ceil(used / TILE)))) continue;
        float4 a = one.Load(q);
        [branch] if (a.z > 0) {
            float4 b = two.Load(q);
            if (b.z <= 0) b = a;
            box = float4(min(box.xy, min(a.xy, b.xy)), max(box.zw, max(a.xy, b.xy)));
        }
    }
    return box;
}
Two ps_boxes(V i) {
    Two o;
    int2 first = int2(i.pos.xy) * BOX;
    o.now = box_of(quick, quick_too, first);
    o.before = EMPTY;
    [branch] if (older > 0.5) o.before = box_of(quick_older, quick_older_too, first);
    return o;
}

float4 reach_of(Texture2D<float4> in_boxes, int2 here) {
    int2 all_of = int2(ceil(ceil(used / TILE) / BOX));
    int2 from = all_of, to = -1;
    float room = BOX * TILE, near_by = room + NEAR_BY - TILE;
    [loop] for (int v = 0; v < all_of.y; v++) {
        // (Eight at a time: so few points with so long a way each mostly wait for what they read.)
        [loop] for (int u = 0; u < all_of.x; u += 8) {
            [unroll] for (int n = 0; n < 8; n++) {
                int2 a = int2(u + n, v);
                float4 box = in_boxes.Load(int3(a, 0));
                bool comes = a.x < all_of.x && all(float2(a - here) * room + box.xy < near_by)
                             && all(float2(a - here) * room + box.zw > -near_by);
                from = comes ? min(from, a) : from;
                to = comes ? max(to, a) : to;
            }
        }
    }
    return float4(from, to);
}
Two ps_reach(V i) {
    Two o;
    int2 here = int2(i.pos.xy);
    o.now = reach_of(boxes, here);
    o.before = float4(0, 0, -1, -1);
    [branch] if (older > 0.5) o.before = reach_of(boxes_older, here);
    return o;
}

void arriving(Texture2D<float4> of_reach, Texture2D<float4> in_boxes, Texture2D<float4> first, Texture2D<float4> second, int2 here,
              out float4 one, out float4 two) {
    one = two = NONE;
    // (From the middle of a tile to that of this place.)
    float2 back = 0.5 * TILE - (float2(here) + 0.5) * LANDING * TILE;
    int2 last = int2(ceil(used / TILE)) - 1;
    int4 among = int4(of_reach.Load(int3(here * LANDING / BOX, 0)));
    int2 from = among.xy, to = among.zw;
    [loop] for (int v = from.y; v <= to.y; v++) {
        [loop] for (int u = from.x; u <= to.x; u++) {
            int2 a = int2(u, v) * BOX;
            float4 box = in_boxes.Load(int3(u, v, 0));
            // (Else none of its tiles gets here.)
            [branch] if (all(a * TILE + back + box.xy < NEAR_BY) && all((a + BOX - 1) * TILE + back + box.zw > -NEAR_BY)) {
                // (A row at a time: these few points with so long a way each mostly wait for what they read.)
                [loop] for (int r = 0; r < BOX; r++) {
                    float4 m[2 * BOX];
                    [unroll] for (int n = 0; n < BOX; n++) {
                        int2 q = a + int2(n, r);
                        float2 to_here = q * TILE + back;
                        m[2 * n] = first.Load(int3(q, 0));
                        m[2 * n + 1] = second.Load(int3(q, 0));
                        [unroll] for (int k = 0; k < 2; k++) {
                            if (any(q > last) || any(abs(to_here + m[2 * n + k].xy) >= NEAR_BY)) m[2 * n + k].z = -1;
                        }
                    }
                    [unroll] for (int c = 0; c < 2 * BOX; c++) {
                        if (m[c].z <= 0) continue;
                        bool alike = all(abs(m[c].xy - one.xy) <= 3);
                        if (m[c].z > one.z) {
                            if (one.z > 0 && !alike) two = one;
                            one = m[c];
                        } else if (!alike && m[c].z > two.z) {
                            two = m[c];
                        }
                    }
                }
            }
        }
    }
}
Pairs ps_arrive(V i) {
    Pairs o;
    int2 here = int2(i.pos.xy);
    arriving(reach, boxes, quick, quick_too, here, o.one, o.two);
    o.older_one = o.older_two = NONE;
    [branch] if (older > 0.5) arriving(reach_older, boxes_older, quick_older, quick_older_too, here, o.older_one, o.older_two);
    return o;
}

// Where steps lead to, each of which is a part of the one before (or more than it, and back: a wall that stretches by
// more than a point from one point to the next, 0.5.136).
float2 led(float2 last, float2 g, float2 next) {
    float2 was = g - last, is = next - g;
    float2 q = clamp(is / (abs(was) > 0.05 ? was : 1e9), -4, 0.8);
    return next + is * q / (1 - q);
}
// What lands at `p`, the nearest of them: `by` leads from where it is now to `p`; its depth. (`of`: as `moves`.)
bool lands(Texture2D<float4> of, float2 p, out float2 by, out float nearest, bool newest) {
    // (What is further off than the first nine counts only if it is so fast that it may get here: the front of a
    // car that passes close by was cut off without them. To the sides only: above and below found next to nothing
    // more on the same car, for as much of the card again.)
    static const float2 around[13] = {
        float2(0, 0), float2(-6, 0), float2(6, 0), float2(0, -6), float2(0, 6),
        float2(-20, 0), float2(20, 0), float2(0, -20), float2(0, 20),
        float2(-44, 0), float2(44, 0), float2(-88, 0), float2(88, 0)
    };
    float3 first[15];
    float apart = 0;
    [unroll] for (int a = 0; a < 13; a++) {
        float2 off = a < 9 ? around[a] : around[a] * finer();
        first[a] = move_in(of, p + off);
        if (a >= 9 && length(first[a].xy) < 0.5 * length(off)) first[a] = float3(first[0].xy, -2);
        float2 d = abs(first[a].xy - first[0].xy);
        apart = max(apart, max(d.x, d.y));
    }
    // (`passing`. It only says where to begin: what is not there is not found.)
    [unroll] for (int c = 0; c < 2; c++) {
        int3 tile = int3(inside(p) / (LANDING * TILE), 0);
        float4 m = float4(0, 0, -1, 0);
        [branch] if (passing > 0) {
            if (newest) m = c == 0 ? arrives.Load(tile) : arrives_too.Load(tile);
            else m = c == 0 ? arrives_older.Load(tile) : arrives_older_too.Load(tile);
        }
        first[13 + c] = m.z > 0 ? m.xyz : float3(first[0].xy, -2);
        float2 far = abs(first[13 + c].xy - first[0].xy);
        apart = max(apart, max(far.x, far.y));
    }
    by = first[0].xy;
    nearest = -1;
    // (Where all around moves alike, as nearly everywhere, one look is enough.)
    int looks = apart < 0.5 ? 1 : 15;
    [loop] for (int n = 0; n < looks; n++) {
        // (What goes as the middle does was looked at with it.)
        if (n > 0 && all(abs(first[n].xy - first[0].xy) < 0.5)) continue;
        // (Something landed already: only what is nearer can be before it. Nor what cannot get here.)
        if (first[n].z <= nearest * 1.02) continue;
        float2 g = first[n].xy, last = 0;
        float3 l = move_in(of, p - g);
        float before_z = 0;
        [loop] for (int k = 0; k < 6; k++) {
            if (all(abs(l.xy - g) < 0.05)) break;
            float2 next = l.xy;
            // (On one surface only. At the edge of a thing they go from it to the street and back, and the middle of the
            // two is nowhere.)
            if (k % 2 == 1 && max(l.z, before_z) < min(l.z, before_z) * 2.5) next = led(last, g, next);
            last = g;
            before_z = l.z;
            g = next;
            l = move_in(of, p - g);
        }
        bool there = all(abs(l.xy - g) < 0.75);
        // There one point and the next go different ways, and what lands at `p` is between them.
        [branch] if (any(abs(l.xy - g) >= 0.05)) {
            float2 h, h2, h3, h4;
            bool whole = between(of, p - g, h);
            whole = between(of, p - h, h2) && whole;
            h2 = led(g, h, h2);
            whole = between(of, p - h2, h3) && whole;
            whole = between(of, p - h3, h4) && whole;
            h3 = led(h2, h3, h4);
            whole = between(of, p - h3, h4) && whole;
            if (whole && all(abs(h4 - h3) < 0.5)) {
                g = h3;
                l = move_in(of, p - g);
                there = true;
            }
        }
        if (there && l.z > nearest * 1.02) { nearest = l.z; by = g; }
    }
    return nearest >= 0;
}

// What is just beside a near thing has some of its colour, and would leave its outline where it was: whether what
// comes from `at` by `by` (depth `z`) is that.
// (0.5.134) `close`: only what has something nearer right beside it, one point away.
bool outline(Texture2D<float4> of, float2 at, float2 by, float z, bool close) {
    static const int2 ring[20] = {
        int2(3, 0), int2(2, 2), int2(0, 3), int2(-2, 2), int2(-3, 0), int2(-2, -2), int2(0, -3), int2(2, -2),
        int2(1, 0), int2(0, 1), int2(-1, 0), int2(0, -1),
        int2(1, 0), int2(1, 1), int2(0, 1), int2(-1, 1), int2(-1, 0), int2(-1, -1), int2(0, -1), int2(1, -1)
    };
    bool is = false;
    int2 from = inside(at);
    [unroll] for (int n = close ? 12 : 0; n < (close ? 20 : 12); n++) {
        float4 m = of.Load(int3(inside(from + ring[n]), 0));
        if (m.z > z * 1.1 && any(abs(m.xy - by) > 1.5) && street_goes(by, m)) is = true;
    }
    return is;
}

float4 ps_lands(V i) : SV_Target {
    float2 by;
    float z;
    bool lies = lands(moves, i.pos.xy, by, z, true), there = lies;
    [branch] if (past > 0 && there) there = !outline(moves, i.pos.xy - by, by, z, false);
    // (w: its depth all the same where it was refused, for `again`.)
    return float4(by, there ? z : -1, lies ? z : -1);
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

// The first thing that lands from `p` along `way`: how far (1e6: none), its move and its depth.
float first(float2 p, float2 way, out float2 by, out float z) {
    static const float steps[15] = { 1, 2, 3, 4, 6, 8, 11, 15, 20, 27, 36, 48, 64, 88, 120 };
    by = 0;
    z = -1;
    [loop] for (int s = 0; s < 15; s++) {
        float2 q = p + way * steps[s];
        if (any(q < 0) || any(q >= used)) break;
        if (landed(q, by, z)) return steps[s];
    }
    by = 0;
    z = -1;
    return 1e6;
}

// The ends of the gap at `p`.
struct Ends {
    float here;    // the depth of the nearer end
    float2 apart;  // how the farther one goes away from it
    float2 to_far; // the way from `p` to the farther one,
    float far;     // how far that is, and its depth
    float far_z;
};

// By what lands on the shortest line through `p` where one end is nearer than the other. What was seen at `p` itself
// does not tell which thing went away: while the camera runs and turns, or from a car, the street moves too, and in
// a part of the gap, or all of it, the picture before had the street there. Then only what is farther than the
// street was taken, the sky. False: no such line.
bool ends_of(float2 p, out Ends e) {
    static const float2 lines[4] = { float2(1, 0), float2(0, 1), float2(0.7, 0.7), float2(-0.7, 0.7) };
    float shortest = 1e6;
    e = (Ends)0;
    [loop] for (int n = 0; n < 4; n++) {
        float2 a, b;
        float za, zb;
        float to_a = first(p, lines[n], a, za), to_b = first(p, -lines[n], b, zb);
        if (to_a + to_b >= shortest || far_alike(min(za, zb)) > max(za, zb) * 0.9) continue;
        shortest = to_a + to_b;
        bool a_near = za > zb;
        e.here = max(za, zb);
        e.apart = a_near ? b - a : a - b;
        e.to_far = a_near ? -lines[n] : lines[n];
        e.far = a_near ? to_b : to_a;
        e.far_z = min(za, zb);
    }
    return shortest < 1e6;
}

// Whether what is kept (its depth `z`) may come out in the gap at `p`, with the `thing` before it (its `moves`), when
// `street_goes` says no: the thing walks or drives by itself. Its shadow lies close behind it; what lies this far
// behind it (m) is as it was kept. Without that, what came out beside people who pass was made of streaks. But only
// on the thing's outside: where it comes again past the gap's farther end, that end is seen through a car's window,
// and what is kept is not as the glass shows it.
static const float DEEP_M = 2.5;
bool comes_out(float2 p, Ends e, float z, float4 thing) {
    static const float past_it[8] = { 4, 10, 18, 28, 42, 60, 84, 112 };
    if (thing.z >= near_plane
        || near_plane / max(z, 1e-9) - near_plane / max(thing.z, 1e-9) <= DEEP_M) return false;
    bool again = false;
    [loop] for (int n = 0; n < 8; n++) {
        float2 by;
        float on;
        if (landed(p + e.to_far * (e.far + past_it[n]), by, on) && on >= e.here * 0.7) again = true;
    }
    return !again;
}

// Whether something broad (this many points) at the gap's farther end lies before what is kept (its depth `z`): a
// pillar behind somebody goes on behind them, and the street that was seen there before is behind it now. Something
// thin, a post, does not, nor the ground, which goes away under what is kept (a plane's depths lie on a line).
static const float BROAD = 24;
bool goes_on_behind(float2 p, Ends e, float z) {
    float2 by;
    float on, before_it = far_alike(z) * 1.25;
    return e.far_z > before_it && landed(p + e.to_far * (e.far + BROAD), by, on) && on > before_it
           && e.far_z + (e.far_z - on) * e.far / BROAD > before_it;
}

// What is kept and comes to the point `p` of the later picture: `by` as in `Placed`, `z` its depth.
bool remembered(float2 p, out float2 by, out float z) {
    by = 0;
    z = -1;
    bool there = false;
    [loop] for (int k = 0; k < 6; k++) {
        float2 q = p - by;
        z = hidden_at.Load(int3(inside(q), 0)).x;
        float2 at = q - jitter, next = seen(later, at, max(z, 0)) - at;
        there = z >= 0 && all(abs(next - by) < 1);
        by = next;
    }
    if (!(there && all(p - by >= 0) && all(p - by < used))) return false;
    float4 thing = moves.Load(int3(inside(p - by), 0));
    bool goes = street_goes(by, thing);
    if (both_ends <= 0) return goes;
    Ends e;
    if (!ends_of(p, e)) return goes;
    return (goes || comes_out(p, e, z, thing)) && !goes_on_behind(p, e, z);
}

// What fills the gap at `p`: what lands at its farther end, along the way the two went apart (one way for the whole
// gap). False too where the near thing was seen at `p` itself: then `behind` has the right one.
bool over_the_gap(float2 p, out float2 by) {
    Ends e;
    by = 0;
    if (!ends_of(p, e) || move_at(p).z >= e.here * 0.9 || (both_ends < 2 && e.here >= near_plane)) return false;
    float l = length(e.apart);
    if (l > 0.5 && beside(p, e.apart / l, e.here, by) <= 2 * l + 4) return true;
    return beside(p, e.to_far, e.here, by) < 1e6;
}

// Nothing lands at `p`: a near thing went from there. What is behind it shows: what is beside the gap, turned
// over at its edge, never the thing itself. First where the thing came from, one way for the whole gap: each
// point its own way breaks it into pieces.
float2 behind(float2 p) {
    static const float2 ways[8] = {
        float2(1, 0), float2(-1, 0), float2(0, 1), float2(0, -1),
        float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
    };
    float2 by, other;
    [branch] if (both_ends > 0 && over_the_gap(p, by)) return by;
    float3 gone = move_at(p);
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

// Of two things that go different ways, on both sides of a gap: whether the farther goes from behind the nearer.
bool parted(float2 p, float2 a, float za, float2 q, float2 b, float zb) {
    return za > zb ? street_goes(b, moves.Load(int3(inside(p - a), 0)))
                   : street_goes(a, moves.Load(int3(inside(q - b), 0)));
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
        if (landed(p - across[n], a, za) && landed(p + across[n], b, zb) && min(za, zb) > here * 0.8
            // (Of one thing: at a pillar of the car you drive and the street beside it a strip as wide as 26 points was
            // closed as a crack.)
            && (both_ends <= 0 || (both_ends < 2 && max(za, zb) >= near_plane) || min(za, zb) > max(za, zb) * 0.8)
            && (past <= 0 || all(abs(a - b) < 3) || !parted(p - across[n], a, za, p + across[n], b, zb))) {
            by = (a + b) * 0.5;
            return true;
        }
    }
    return false;
}

// Where the thing seen at the point `p` (depth `z`) is, from the camera (m).
float3 spot(float2 p, float z) { return ray(p - jitter) * (near_plane / max(z, 1e-9)); }

// Whether what is at a point lies as the ground does; where it is.
bool flat(int2 q, out float3 here) {
    float2 c = float2(q) + 0.5;
    here = spot(c, depths.Load(int3(q, 0)));
    float3 right = spot(c + float2(3, 0), depths.Load(int3(inside(c + float2(3, 0)), 0))) - here;
    float3 down = spot(c + float2(0, 3), depths.Load(int3(inside(c + float2(0, 3)), 0))) - here;
    float3 over = cross(down, right);
    return dot(over, up) >= 0.8 * length(over);
}

// A wheel's parts go all ways as it turns: on by those ways it tears, the road shines through, and its lower
// part, which goes slowest, is left behind. Where the car as a whole brings a part of itself, which goes only a
// little another way, that is what is there. (A leg goes quite another way than the body.) `z`: what landed, `by`.
bool brought(float2 p, float z, inout float2 by) {
    float4 m = mover_at(p);
    [branch] if (m.w <= 0) return false;
    // (Near the ground a wheel is no nearer than the road seen beside it.)
    if (z > m.z * 1.05) return false;
    float3 there;
    [branch] if (z > m.z * 0.8) {
        int2 q = inside(p - by);
        if (moves.Load(int3(q, 0)).w > 0.5 || !flat(q, there)) return false;
    }
    float2 way = m.xy * part;
    float l = length(way);
    if (l < 2) return false;
    // (Not at its edges: they land by their own ways already.)
    float2 in_it = way / l * 3;
    float4 a = moves.Load(int3(inside(p - way), 0));
    float4 b = moves.Load(int3(inside(p - way + in_it), 0)), c = moves.Load(int3(inside(p - way - in_it), 0));
    float least = max(z, m.z * 0.7);
    if (min(a.w, min(b.w, c.w)) <= 0.5 || min(a.z, min(b.z, c.z)) < least || length(a.xy - way) > 0.5 * l) return false;
    by = way;
    return true;
}

float3 lit_at(Texture2D<float4> of, float2 at) { return of.SampleLevel(smooth_clamp, at / used, 0).rgb; }
float differ(float3 a, float3 b) { return dot(abs(a - b), 1.0 / 3); }

// By how much the light at the point `p` was there before less the way `way`.
float off_along(float2 p, float2 way) {
    float2 at = p - jitter;
    return differ(lit_at(light, at), lit_at(light_before, seen(turned, at, 0) - float2(way.x * grown, way.y)));
}

// How far the light goes along at the point `p` of the later picture (`z`: the depth of what is
// there): 0, it lies still, to 1, it is what it was at `p` less the way of the thing near by. That has
// to have been so from the picture before to this one, and lying still not. `k`: its way, in parts of the thing's.
float goes_along(float2 p, float z, out float k) {
    k = 1;
    float4 m = mover_at(p);
    [branch] if (m.w <= 0) return 0;
    // On the ground about as far off as the thing. (The nearer, the further it goes in the picture.)
    float far = moves.Load(int3(inside(p - m.xy * part), 0)).z;
    [branch] if (far > m.z * 1.6 || far < m.z * 0.5) return 0;
    k = far / m.z;
    float2 way = m.xy * k, from = p - way * part;
    int2 q = inside(from);
    [branch] if (moves.Load(int3(q, 0)).w > 0.5) return 0;
    float3 here;
    if (!flat(q, here) || abs(dot(spot(p, z) - here, up)) > 0.4) return 0;
    float along = off_along(from, way);
    // (A shadow that went less far than that: between its edge and where that would bring it to, it lay still.)
    float2 ahead = from + way * 0.5;
    if (moves.Load(int3(inside(ahead), 0)).w <= 0.5) along = max(along, off_along(ahead, way) * 0.7);
    float2 at = from - jitter;
    float still = differ(lit_at(light, at), lit_at(light_before, seen(before, at, depths.Load(int3(q, 0)))));
    return saturate((still - 1.5 * along - 0.02) / 0.04) * m.w;
}

// Where the light is read that comes to the ground seen at the point `q` of this picture (depth `z`): as far back as
// `way` (m) goes in this part of a picture.
float2 light_from(float2 q, float z, float3 way) { return seen_at(spot(q, z) - way * part, q - jitter) + jitter; }

// Where somebody nearer stands before the place the light would be read from, a piece of the shadow stayed behind on the
// road, with a rim of their colour. There the ground is shown as the picture before had it, if that saw it: below 0, how
// far it is another.
float ground_before(float2 q, float z) {
    float3 here;
    // (The ground itself only: not the post's own edge, nor leaves.)
    if (older < 0.5 || !flat(inside(q), here)) return 0;
    float2 then = seen(before, q - jitter, z);
    if (!was_seen(then, depth_then(spot(q, z)))) return 0;
    return -saturate((differ(lit_at(light, q - jitter), lit_at(light_before, then)) - 0.02) / 0.04);
}

// (`on_road`) As `goes_along`, for the ground at the point `q` of this picture, with its depth: 0 to 1; below 0:
// `ground_before`.
float goes_on_road(float2 q, float z) {
    float4 m = ground_at(q);
    [branch] if (m.w <= 0 || z > m.w * 1.9 || z < m.w * 0.45 || length(m.xyz) < (my_shadow > 0 ? 0.005 : 0.03)) return 0;
    float3 way = over_ground(m.xyz), x = spot(q, z), here;
    float2 from = light_from(q, z, way);
    int2 f = inside(from);
    [branch] if (any(from < 1) || any(from > used - 1)) return 0;
    // (Three points round it: as far as `flat` looks.)
    float nearer = 0;
    [unroll] for (int k = 0; k < 9; k++)
        nearer = max(nearer, depths.Load(int3(inside(f + int2(k % 3 - 1, k / 3 - 1) * 3), 0)));
    [branch] if (nearer > m.w * 1.3 && nearer > z * 1.3) return ground_before(q, z);
    [branch] if (moves.Load(int3(f, 0)).w > 0.5) return 0;
    if (!flat(f, here) || abs(dot(x - here, up)) > 0.4) return 0;
    // (`ps_own`) Your hips and legs do not go as one piece: where the three places below did not agree, bits of the old
    // edge stayed beside the new one. Between two pictures it is enough that the light changed here from the one to the
    // other, or that both, each led here, show another light than either has here (a thin arm that went by).
    [branch] if (my_shadow > 0 && part < 0) {
        float4 tile = ground.Load(int3(inside(q) / TILE, 0));
        [branch] if (tile.w > 0 && tile.z == 0 && dot(x, up) < -BELOW_M) {
            if (older > 0.5 && !was_seen(seen_at(to_before(x), -9), depth_then(x))) return 0;
            float2 at = q - jitter;
            float3 now = lit_at(light, at), then = lit_at(light_before, seen_at(to_before(x), at));
            float3 led = lit_at(light, from - jitter), led_then = lit_at(light_before, seen_at(to_before(x - way * (1 + part)), at));
            float passes = min(differ(led, now), differ(led_then, then)) - 1.5 * differ(led, led_then);
            passes = darker(led, now) > 0.25 && darker(led_then, then) > 0.25 ? saturate((passes - 0.02) / 0.04) : 0;
            return max(saturate((darker(now, then) - 0.2) / 0.1), passes);
        }
    }
    // Asked where the ground is, where the light is read, and half way: behind a shadow that goes away the two ends are
    // both in it or both out of it in one of the pictures, and only all three say that it went.
    float along = 0, still = 0;
    [loop] for (int n = 0; n < 3; n++) {
        float3 at = x - way * (part * n * 0.5);
        float2 now = seen_at(at, q - jitter);
        if (moves.Load(int3(inside(now + jitter), 0)).w > 0.5) continue;
        float3 is = lit_at(light, now);
        along = max(along, differ(is, lit_at(light_before, seen_at(to_before(at - way), now))));
        still = max(still, differ(is, lit_at(light_before, seen_at(to_before(at), now))));
    }
    return saturate((still - 1.5 * along - 0.02) / 0.04);
}

// (0.5.131) What the picture before the newest shows at the point `p` of the later picture, which lies between the
// two: what a thing of the newest hides was beside it then, and what has left the newest at its rim was in the one
// before. `by` and `z` as `lands` gives them, from that picture's points. Looked for only where the newest shows
// nothing: that is a few points in a hundred. 0: it is not there; 1: it is; 2: it is, but near something nearer.
// (The view grows wider while the head turns fast: then a place in the two is not the same way from the camera. All of the
// picture before is in its own width. `by` leads to `p` from where its colours are, `way` is how it went in this width.)
float in_width(float x, float wider) { return ((x / used.x * 2 - 1 + lens.x) * wider - lens.x + 1) * 0.5 * used.x; }
float2 older_place(float2 p) {
    return float2(shape == 1 ? p.x + jitter_older.x - jitter.x : in_width(p.x - jitter.x, shape) + jitter_older.x,
                  p.y + jitter_older.y - jitter.y);
}
int from_older(float2 p, out float2 by, out float z, out float2 way) {
    float2 here = p - jitter;
    p = older_place(p);
    float2 move;
    bool there = lands(moves_older, p, move, z, false);
    float2 at = p - move;
    by = way = move;
    [branch] if (shape != 1) {
        by.x = here.x - (at.x - jitter_older.x);
        way.x = here.x - in_width(at.x - jitter_older.x, 1 / shape);
    }
    if (!there || any(at < 1) || any(at > used - 1)) return 0;
    // (What stays as the game drew it, with `held`, is where the newest has it.)
    // (0.5.136) Only what moves by itself: a wall at 0.8 m beside a fast car stands still, and was refused too.
    [branch] if (held > 0 && z > near_plane / held) {
        if (moves_older.Load(int3(inside(at), 0)).w > 0.5) return 0;
    }
    if (!outline(moves_older, at, move, z, false)) return 1;
    [branch] if (again > 0) return outline(moves_older, at, move, z, true) ? 0 : 2;
    return 0;
}

struct Placed {
    // x, y: from where it is read to the point itself; z: how far the light goes along (`goes_along`); w: its way,
    // or -1: it is read in what is kept (`hidden`), -2: in the picture before (`colors_older`)
    float4 by : SV_Target0;
    float depth : SV_Target1;
    float2 back : SV_Target2; // from a point of the later picture to where it was (as the game's motion)
};
// Whether something that stands still and was in the newest picture lands at `q`, about as far off as `z`.
bool still_at(float2 q, float z, out float2 by, out float there) {
    if (!landed(q, by, there) || any(q < 0) || any(q >= used)) return false;
    float2 from = q - by;
    return all(from >= 1) && all(from <= used - 1) && there < z * 2.5 && moves.Load(int3(from, 0)).w <= 0.5;
}
// (0.5.136) What stood at `p` has left the newest picture, and the one before has it behind the mirror or not yet: its last
// points were drawn out to streaks, a third of the side window wide on the motorway. In place of them what is beside
// that, turned over at its edge; and along the way all goes by there, on which the top of a wall and the lines on the
// road go straight on.
bool goes_by(float2 p, float z, inout float2 by) {
    static const float steps[16] = { 2, 5, 9, 14, 20, 28, 38, 50, 65, 83, 105, 130, 165, 210, 260, 320 };
    float2 at = p - jitter, way = seen(later, at, near_plane / 4) - seen(later, at, 0);
    float l = length(way), n = 0, there, far_there, missed = 0;
    if (l < 4) return false;
    way /= l;
    float2 m, other;
    [loop] for (int s = 0; s < 32 && n == 0; s++) {
        float2 to = s % 2 == 0 ? way : -way;
        if (still_at(p + to * steps[s / 2], z, m, there)) {
            n = steps[s / 2];
            missed = s < 2 ? 0 : steps[s / 2 - 1];
            way = to;
        }
    }
    if (n == 0) return false;
    [loop] for (int t = 0; t < 6; t++) {
        float middle = (n + missed) * 0.5;
        if (still_at(p + way * middle, z, other, far_there)) { n = middle; m = other; there = far_there; } else missed = middle;
    }
    by = m - way * n;
    // (Less far over where the mirror or the window's frame is in the way.)
    static const float over[3] = { 2, 1.5, 1.2 };
    [loop] for (int o = 0; o < 3; o++) {
        float2 to = way * over[o] * n;
        if (still_at(p + to, z, other, far_there) && far_there < there * 2 && far_there > there * 0.4) {
            by = other - to;
            break;
        }
    }
    return true;
}
// (`Placed::back`) The same of what stands still at the depth `z` and is seen at `p`.
float2 street_back(float2 p, float z) {
    float2 at = p - jitter, by = 0;
    [unroll] for (int n = 0; n < 3; n++) by = seen(later, at - by, z) - (at - by);
    at -= by;
    return (leads > 0 ? (seen(before, at, z) - at) * leads : 0) - by;
}
Placed ps_places(V i) {
    Placed o;
    float z;
    float2 by, closed;
    bool near_one = false, gap = !landed(i.pos.xy, by, z);
    [branch] if (whole > 0) near_one = brought(i.pos.xy, z, by);
    // (At the rim what lands is the picture's last point, drawn out: what it comes from is no longer in it.)
    bool left = any(i.pos.xy - by < 0) || any(i.pos.xy - by > used);
    // (`passing`) A post that has left the newest picture, or is behind the window's frame there, is in none of its
    // points: what lands is the sky behind it. So where something fast and nearer comes to lie, of the picture before,
    // that one is asked too.
    bool passes = false;
    [branch] if (passing > 0 && older > 0.5 && !near_one && !gap && !left) {
        int3 tile = int3(inside(older_place(i.pos.xy)) / (LANDING * TILE), 0);
        passes = max(arrives_older.Load(tile).z, arrives_older_too.Load(tile).z) > z * 1.1;
    }
    [branch] if (older > 0.5 && !near_one && (gap || left || passes)) {
        float2 then, way;
        float far;
        int there = from_older(i.pos.xy, then, far, way);
        [branch] if (passes && there > 0) {
            // (Where it is in the newest. Were it to be seen there, it would have landed.)
            float2 now_at = i.pos.xy + way * (-part / max(1 + part, 0.1));
            bool gone = any(now_at < 1) || any(now_at > used - 1) || depths.Load(int3(inside(now_at), 0)) > far * 1.1;
            if (!gone || far <= z * 1.1) there = 0;
        }
        // (Both refuse what lies within three points of something nearer, as it may have some of that one's colour; and
        // where both did, a line right along somebody's outline was guessed from what is beside it. What is more than
        // one point away is far better than a guess: the newest first.)
        [branch] if (again > 0 && there != 1 && !passes) {
            float4 raw = landings.Load(int3(inside(i.pos.xy), 0));
            float2 at = i.pos.xy - raw.xy;
            [branch] if (raw.w >= 0 && all(at >= 0) && all(at <= used) && !outline(moves, at, raw.xy, raw.w, true)) {
                by = raw.xy;
                z = raw.w;
                gap = false;
                there = 0;
            }
        }
        [branch] if (there > 0) {
            o.by = float4(then, 0, -2);
            o.depth = far;
            // (On to the newest picture as it went from the one before until now.)
            o.back = way * (-part / max(1 + part, 0.1));
            [branch] if (flat_marks > 0 && far > near_plane / 1.3) {
                // (As the newest has it too: the one before may have been left out, or not have had it yet.)
                int3 by_then = int3(inside(then), 0), by_now = int3(inside(i.pos.xy + o.back), 0);
                if (flat_marks > 1.5 && flat_marks < 2.5 && marks_before.Load(by_then) > 0.5) o.depth = min(far, flat_before.Load(by_then));
                if (marks.Load(by_now) > 0.5) o.depth = min(o.depth, flat_depths.Load(by_now));
                if (o.depth < far * 0.5) o.back = street_back(i.pos.xy, o.depth);
            }
            return o;
        }
    }
    [branch] if (gap && !near_one) {
        near_one = cracked(i.pos.xy, closed);
        [branch] if (!near_one && past > 0 && remembered(i.pos.xy, by, z)) {
            o.by = float4(by, 0, -1);
            o.depth = z;
            o.back = -by;
            float2 at = i.pos.xy - by - jitter;
            if (leads > 0) o.back += (seen(before, at, z) - at) * leads;
            return o;
        }
        by = near_one ? closed : behind(i.pos.xy);
    }
    [branch] if (left && !gap && !near_one && passing > 0) goes_by(i.pos.xy, z, by);
    int3 from = int3(inside(i.pos.xy - by), 0);
    o.depth = depths.Load(from);
    o.back = -by;
    float along = 0, k = 1;
    // (A thing's own points take nothing along.)
    bool bears = lit > 0 && !near_one && moves.Load(from).w <= 0.5;
    [branch] if (bears && (on_road > 0 || my_shadow > 0)) {
        along = goes_on_road(i.pos.xy - by, o.depth);
        if (along != 0) k = 0; // (So `ps_colors` knows it from the other way.)
    }
    [branch] if (bears && on_road <= 0 && along == 0) {
        // (In a gap: as what is beside it, which fills it.)
        float2 at = gap ? float2(from.xy) + 0.5 + moves.Load(from).xy : i.pos.xy;
        along = goes_along(at, o.depth, k);
        if (gap && along > 0) {
            float2 way = mover_at(i.pos.xy).xy * k, at_first = i.pos.xy - way * part;
            if (moves.Load(int3(inside(at_first), 0)).w > 0.5) along = 0;
            else along *= saturate((0.10 - off_along(at_first, way)) / 0.04);
        }
    }
    o.by = float4(by, along, k);
    [branch] if (leads > 0) {
        float2 m = motion.Load(from) * motion_scale;
        [branch] if (glass > 0 && moves.Load(from).w > 1.5 && o.depth > near_plane / 1.3)
            m = with_cabin(float2(from.xy) + 0.5 - jitter, o.depth);
        o.back += m * leads;
    }
    // (0.5.136) For the two eyes a crack lies on the street behind it, as its thin rays do, whose depth counts for
    // nothing there: else its middle stands apart from them in one eye, and bends the street beside it.
    [branch] if (flat_marks > 0) {
        float was = o.depth;
        o.depth = flat_depths.Load(from);
        [branch] if (o.depth < was * 0.5) o.back = street_back(i.pos.xy, o.depth);
    }
    return o;
}

// --- 4: the picture ---

// A cubic (`crisp` 0.5: Catmull-Rom) in five reads, kept within the four pixels around (no rings beside edges). (`of`: as `colors`.)
float4 fine(Texture2D<float4> of, float2 p) {
    float2 mid = floor(p - 0.5) + 0.5;
    float2 f = p - mid;
    float2 w0 = crisp * f * (-1.0 + f * (2.0 - f));
    float2 w1 = 1.0 + f * f * (crisp - 3.0 + (2.0 - crisp) * f);
    float2 w2 = f * (crisp + f * (3.0 - 2.0 * crisp + (crisp - 2.0) * f));
    float2 w3 = crisp * f * f * (f - 1.0);
    float2 w12 = w1 + w2;
    float2 t0 = (mid - 1) / size, t3 = (mid + 2) / size, t12 = (mid + w2 / w12) / size;
    float3 c = 0;
    float sum = 0, w;
    w = w12.x * w0.y;  c += of.SampleLevel(smooth_clamp, float2(t12.x, t0.y), 0).rgb * w;  sum += w;
    w = w0.x * w12.y;  c += of.SampleLevel(smooth_clamp, float2(t0.x, t12.y), 0).rgb * w;  sum += w;
    w = w12.x * w12.y; c += of.SampleLevel(smooth_clamp, t12, 0).rgb * w;                  sum += w;
    w = w3.x * w12.y;  c += of.SampleLevel(smooth_clamp, float2(t3.x, t12.y), 0).rgb * w;  sum += w;
    w = w12.x * w3.y;  c += of.SampleLevel(smooth_clamp, float2(t12.x, t3.y), 0).rgb * w;  sum += w;
    float2 at = (mid + 0.5) / size;
    float4 r = of.GatherRed(smooth_clamp, at);
    float4 g = of.GatherGreen(smooth_clamp, at);
    float4 b = of.GatherBlue(smooth_clamp, at);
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
    float4 at[4] = {
        places.Load(int3(inside(corner), 0)), places.Load(int3(inside(corner + float2(1, 0)), 0)),
        places.Load(int3(inside(corner + float2(0, 1)), 0)), places.Load(int3(inside(corner + 1), 0))
    };
    float2 apart = max(abs(at[0].xy - at[1].xy), max(abs(at[0].xy - at[2].xy), abs(at[0].xy - at[3].xy)));
    float4 mean = lerp(lerp(at[0], at[1], f.x), lerp(at[2], at[3], f.x), f.y), one = mean;
    // At an edge every pixel takes what the nearest of the four around that lands here does. (Looking anew from
    // each pixel, as the points do, took more of the card than all the rest.)
    [branch] if (any(apart >= 0.5)) {
        float4 z;
        float nearest = -1;
        [unroll] for (int n = 0; n < 4; n++) {
            float3 l = move_at(p - at[n].xy);
            z[n] = l.z;
            // (One that is read in the picture before says nothing of this one.)
            if (at[n].w > -1.5 && all(abs(l.xy - at[n].xy) < 0.75) && l.z > nearest * 1.02) { nearest = l.z; one = at[n]; }
        }
        // (The four are of one thing that stretches, as the road beside a car: between them, as above.)
        bool alike = all(apart < 4)
                     && max(max(z.x, z.y), max(z.z, z.w)) <= min(min(z.x, z.y), min(z.z, z.w)) * 1.2;
        if (alike) one = mean;
        else if (nearest < 0) {
            // (None does: beside a gap. The farthest, never the near thing once more.)
            float least = 1e6;
            [unroll] for (int k = 0; k < 4; k++) {
                if (at[k].w > -1.5 && z[k] < least) { least = z[k]; one = at[k]; }
            }
        }
    }
    float4 here = at[(f.x >= 0.5 ? 1 : 0) + (f.y >= 0.5 ? 2 : 0)];
    [branch] if (here.w < -1.5) {
        // (Between the four where all are of one thing there.)
        bool alike = all(float4(at[0].w, at[1].w, at[2].w, at[3].w) < -1.5) && all(apart < 4);
        return fine(colors_older, i.pos.xy - (alike ? mean.xy : here.xy) * ratio);
    }
    [branch] if (here.w < 0) return float4(recalled(hidden, hidden_at, p - here.xy), 1);
    float2 by = one.xy * ratio;
    // (What does not move is the same picture, to the bit.)
    float4 color;
    [branch] if (all(abs(by) < 0.02)) color = colors.Load(int3(i.pos.xy, 0));
    else color = fine(colors, i.pos.xy - by);
    // (`goes_on_road` told it, not `goes_along`.)
    bool over = on_road > 0;
    [unroll] for (int j = 0; j < 4; j++) over = over || (at[j].z != 0 && at[j].w == 0);
    [branch] if (over && any(float4(at[0].z, at[1].z, at[2].z, at[3].z) < 0)) {
        // (Each of the four by itself: between one that goes along and one from before there is no third.)
        float4 each = float4(at[0].z, at[1].z, at[2].z, at[3].z);
        float4 share = float4((1 - f.x) * (1 - f.y), f.x * (1 - f.y), (1 - f.x) * f.y, f.x * f.y);
        float goes = dot(max(each, 0), share), was = dot(max(-each, 0), share);
        float2 q = p - one.xy;
        float z = depths.Load(int3(inside(q), 0));
        float2 from = light_from(q, z, over_ground(ground_at(q).xyz)) - jitter;
        return color * (1 - goes - was) + fine(colors, from * ratio) * goes
               + fine(colors_older, seen(before, q - jitter, z) * ratio) * was;
    }
    [branch] if (one.z > 0.004) {
        // The ground with the light that came along.
        float2 way = mover_at(p).xy * one.w * part;
        [branch] if (over) {
            float2 q = p - one.xy;
            way = p - light_from(q, depths.Load(int3(inside(q), 0)), over_ground(ground_at(q).xyz));
        }
        color = lerp(color, fine(colors, i.pos.xy - way * ratio), one.z);
    }
    return color;
}
