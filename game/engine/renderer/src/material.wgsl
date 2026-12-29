struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) alpha: f32,
    @location(3) @interpolate(flat) layer: i32,
}

@group(0) @binding(0) var<uniform> camera: array<vec4f, 3>;
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var tile_sampler: sampler;

@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec4f,
                  @location(2) misc: vec4f) -> Vertex {
    let face = id / 6u;
    let corners = array(0u, 1u, 3u, 0u, 3u, 2u);
    // The UV bases have normals +X, -Y and +Z. Reverse the opposite
    // faces without mirroring their texture coordinates.
    let reverse = face == 0u || face == 3u || face == 4u;
    let i = id % 6u;
    let corner = corners[select(i, 5u - i, reverse)];
    let uv = vec2f(f32(corner & 1u), f32(corner >> 1u));
    let c = uv - 0.5;
    let side = f32(face & 1u) - 0.5;
    let axes = array(vec3f(side, c), vec3f(c.x, side, c.y), vec3f(c, side));
    let p = block.xyz + axes[face / 2u] * block.w - camera[2].xyz;
    // Orthographic orbit around the focus point. Larger camera-space z is
    // nearer, WebGPU depth is 0..1.
    let x = dot(p.xz, vec2f(camera[0].x, -camera[0].y));
    let z = dot(p.xz, camera[0].yx);
    let y = p.y * camera[1].y - z * camera[1].x;
    let depth = p.y * camera[1].x + z * camera[1].y;
    return Vertex(vec4f(vec2f(x, y) * camera[0].zw, 0.5 - depth / 60.0, 1),
                  uv, tint.rgb, tint.a, i32(misc.x));
}

@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let c = textureSample(tiles, tile_sampler, in.uv, in.layer);
    return vec4f(c.rgb * in.tint, c.a * in.alpha);
}

@fragment fn fragment_cutout(in: Vertex) -> @location(0) vec4f {
    let c = textureSample(tiles, tile_sampler, in.uv, in.layer);
    if (c.a * in.alpha) < 0.5 {
        discard;
    }
    return vec4f(c.rgb * in.tint, c.a * in.alpha);
}
