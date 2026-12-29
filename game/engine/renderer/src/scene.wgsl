struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}

@group(0) @binding(0) var<uniform> camera: vec4f;

@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f) -> Vertex {
    let face = id / 6u;
    let corners = array(0u, 1u, 3u, 0u, 3u, 2u);
    let corner = corners[id % 6u];
    let uv = vec2f(f32(corner & 1u), f32(corner >> 1u)) - 0.5;
    let side = f32(face & 1u) - 0.5;
    let axes = array(vec3f(side, uv), vec3f(uv.x, side, uv.y), vec3f(uv, side));
    let p = block.xyz + axes[face / 2u] * block.w - vec3f(0, 3.5, 0);
    // Orthographic orbit. Larger camera-space z is nearer, WebGPU depth is 0..1.
    let x = dot(p.xz, vec2f(camera.x, -camera.y));
    let z = dot(p.xz, camera.yx);
    let y = p.y * 0.8660254 - z * 0.5;
    let depth = p.y * 0.5 + z * 0.8660254;
    let light = array(0.85, 0.63, 0.45, 1.0, 0.71, 0.91);
    return Vertex(vec4f(vec2f(x, y) * camera.zw, 0.5 - depth / 40.0, 1),
                  tint * light[face]);
}

@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    return vec4f(in.color, 1);
}
