struct Sky {
    @builtin(position) position: vec4f,
    @location(0) screen: vec2f,
}
struct Atmosphere {
    time: vec4f,
    rotation: vec4f,
    camera: vec4f,
}
@group(0) @binding(0) var<uniform> sky: Atmosphere;
@group(1) @binding(0) var atlas: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let p = vec2f(f32(id & 1u), f32(id >> 1u)) * 4. - 1.;
    return Sky(vec4f(p, 0, 1), p);
}

// Invert the 70-degree projection in play.wgsl. Translation only moves clouds.
fn world_ray(screen: vec2f) -> vec3f {
    let r = sky.rotation;
    let p = screen * vec2f(sky.camera.x, 1.) / 1.428148;
    let xz = (r.z - p.y*r.w)*r.xy + p.x*vec2f(-r.y,r.x);
    return normalize(vec3f(xz.x, r.w + p.y*r.z, xz.y));
}

@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    let ray = world_ray(in.screen);
    return sky_color(ray,sky.time,sky.camera);
}
