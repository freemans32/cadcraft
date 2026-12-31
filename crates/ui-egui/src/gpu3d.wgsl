// perso-3d: the realistic style on the graphics card (gpu3d.rs). The numbers are `cadcraft_3d_render::card::Card::view`.
struct View {
    cam: mat4x4<f32>,
    sun: mat4x4<f32>,
    // w: 1 in perspective.
    back: vec4<f32>,
    // w: how far off a face its shadow is read.
    sun_dir: vec4<f32>,
    // x: ground height, y: how far it is drawn, z: 1 when it shows.
    ground: vec4<f32>,
    // The scene's centre, and mm per drawing unit.
    centre: vec4<f32>,
    // The eye from the centre, and how far a line comes towards it, a share of its distance.
    eye: vec4<f32>,
    // How far a line comes towards the eye in a parallel view.
    nudge: vec4<f32>,
    chosen: vec4<f32>,
}
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var shadow: texture_depth_2d;
@group(0) @binding(2) var compare: sampler_comparison;
@group(0) @binding(3) var tiles: texture_2d_array<f32>;
@group(0) @binding(4) var tiling: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) extra: vec4<i32>,
}
struct Out {
    @invariant @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) extra: vec4<i32>,
}

@vertex fn vs(v: In) -> Out {
    var o: Out;
    o.clip = view.cam * vec4<f32>(v.pos, 1.0);
    o.world = v.pos;
    o.normal = v.normal;
    o.colour = v.colour;
    o.uv = v.uv;
    o.extra = v.extra;
    return o;
}

// How much of the pixel a pierced face covers here, as `metalwork::covers` on the processor: 1 or 0 where the bars are seen,
// their share (0.3 at least, or a mesh would vanish) where a pixel is wider than one.
fn covers(world: vec3<f32>, n: vec3<f32>, code: i32, way: i32, pixel: f32) -> f32 {
    if code == 0 { return 1.0; }
    let p = (world + view.centre.xyz) * view.centre.w;
    let low = code & 63;
    var pitch = vec2<f32>(40.0, 40.0);
    var wide = vec2<f32>(15.0, 15.0);
    if (code & 192) == 128 {
        pitch = vec2<f32>(f32(low) * 5.0);
        wide = vec2<f32>(5.0);
    } else if (code & 192) == 192 {
        pitch = vec2<f32>(f32((low & 7) + 1) * 12.5, f32((low >> 3u) + 1) * 5.0);
        wide = vec2<f32>(6.0, 5.0);
    }
    let a = f32(way) / 256.0 * 3.14159265;
    var u = p.x * cos(a) + p.y * sin(a);
    var v = p.y * cos(a) - p.x * sin(a);
    if abs(n.z) <= 0.7 {
        u = dot(p.xy, normalize(vec2<f32>(-n.y, n.x)));
        v = p.z;
    }
    if pixel > min(wide.x, wide.y) {
        let open = vec2<f32>(1.0) - wide / pitch;
        return max(1.0 - open.x * open.y, 0.3);
    }
    return select(0.0, 1.0, u - floor(u / pitch.x) * pitch.x < wide.x || v - floor(v / pitch.y) * pitch.y < wide.y);
}

fn reaches(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let texel = 1.0 / f32(textureDimensions(shadow).x);
    let c = view.sun * vec4<f32>(p + n * view.sun_dir.w, 1.0);
    let at = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    var lit = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            lit += textureSampleCompareLevel(shadow, compare, at + vec2<f32>(f32(i), f32(j)) * texel, c.z);
        }
    }
    // Beyond what the map holds, nothing is in the way.
    let inside = all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(1.0)) && c.z <= 1.0;
    return select(1.0, lit / 9.0, inside);
}

@fragment fn fs(o: Out) -> @location(0) vec4<f32> {
    let sampled = textureSample(tiles, tiling, o.uv, max(o.extra.x, 0)).rgb;
    let pixel = length(fwidth(o.world)) * view.centre.w * 0.7;
    var towards = view.back.xyz;
    if view.back.w == 1.0 { towards = view.eye.xyz - o.world; }
    var n = normalize(o.normal);
    if dot(n, towards) < 0.0 { n = -n; }
    let matter = covers(o.world, n, o.extra.y, o.extra.z, pixel);
    if matter == 0.0 { discard; }
    var base = o.colour.rgb;
    if o.extra.x >= 0 { base = sampled; }
    let glows = o.extra.w == 1;
    let sky = select(0.52 + 0.05 * n.z + 0.12 * abs(dot(n, view.back.xyz)), 1.0, glows);
    let sun = select(0.48 * max(dot(n, view.sun_dir.xyz), 0.0), 0.0, glows);
    let lit = sun * reaches(o.world, n);
    let k = vec3<f32>(sky * 0.97 + lit, sky + lit * 0.97, sky * 1.05 + lit * 0.88);
    // A pierced face is opaque where it has matter: its share of the pixel picks the samples it takes.
    return vec4<f32>(base * k, o.colour.a * matter);
}

// The selection over a face: half and half with what is there.
@fragment fn fs_chosen(o: Out) -> @location(0) vec4<f32> {
    if covers(o.world, normalize(o.normal), o.extra.y, o.extra.z, 0.0) == 0.0 { discard; }
    return vec4<f32>(view.chosen.rgb, 0.5);
}

struct Cast {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(4) @interpolate(flat) extra: vec4<i32>,
}
// The same face as the sun sees it, to fill its map: only what is matter casts a shadow.
@vertex fn vs_shadow(v: In) -> Cast {
    return Cast(view.sun * vec4<f32>(v.pos, 1.0), v.pos, v.normal, v.extra);
}
@fragment fn fs_shadow(o: Cast) {
    if covers(o.world, normalize(o.normal), o.extra.y, o.extra.z, 0.0) == 0.0 { discard; }
}

struct Stroke {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec4<f32>,
}
// A line wins against the face it lies on: drawn a little nearer than it is.
@vertex fn vs_line(@location(0) pos: vec3<f32>, @location(1) colour: vec4<f32>) -> Stroke {
    var p = pos;
    if view.back.w == 1.0 { p += (view.eye.xyz - p) * view.eye.w; } else { p += view.nudge.xyz; }
    return Stroke(view.cam * vec4<f32>(p, 1.0), colour);
}
@fragment fn fs_line(o: Stroke) -> @location(0) vec4<f32> {
    return o.colour;
}
// What is drawn so far, for colour 7: black on what is light, white on what is dark.
@group(1) @binding(0) var under: texture_2d<f32>;
@fragment fn fs_ink(o: Stroke) -> @location(0) vec4<f32> {
    let c = textureLoad(under, vec2<i32>(o.clip.xy), 0).rgb;
    let light = c.r + c.g + c.b > 330.0 / 255.0;
    return vec4<f32>(vec3<f32>(select(1.0, 0.0, light)), 1.0);
}
// Where one face meets another the light is a little lower: what multiplies what is there.
@fragment fn fs_edge(o: Stroke) -> @location(0) vec4<f32> {
    return vec4<f32>(0.7, 0.7, 0.7, 1.0);
}
@fragment fn fs_line_chosen(o: Stroke) -> @location(0) vec4<f32> {
    return vec4<f32>(view.chosen.rgb, 0.5);
}

struct Back {
    @builtin(position) clip: vec4<f32>,
    @location(0) down: f32,
}
@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> Back {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return Back(vec4<f32>(p, 0.0, 1.0), 0.5 - p.y * 0.5);
}
@fragment fn fs_sky(o: Back) -> @location(0) vec4<f32> {
    return vec4<f32>(mix(vec3<f32>(0.62, 0.74, 0.86), vec3<f32>(0.91, 0.93, 0.94), o.down), 1.0);
}

struct Land {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}
@vertex fn vs_land(@builtin(vertex_index) i: u32) -> Land {
    var q = array<vec2<f32>, 6>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let world = vec3<f32>(q[i] * view.ground.y, view.ground.x);
    return Land(view.cam * vec4<f32>(world, 1.0), world);
}
@fragment fn fs_land(o: Land) -> @location(0) vec4<f32> {
    let k = 0.62 + 0.46 * reaches(o.world, vec3<f32>(0.0, 0.0, 1.0));
    let fade = clamp((length(o.world.xy) / view.ground.y - 0.35) / 0.65, 0.0, 1.0);
    return vec4<f32>(vec3<f32>(0.74, 0.73, 0.69) * k, (1.0 - fade) * view.ground.z);
}
