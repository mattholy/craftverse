struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
    @location(1) edge: vec3f,
}

struct View {
    orbit: vec4f,
    eye: vec4f,
    rotation: vec4f,
    selection: vec4f,
}
@group(0) @binding(0) var<uniform> view: View;

@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f) -> Vertex {
    let face = id / 6u;
    let corners = array(0u, 1u, 3u, 0u, 3u, 2u);
    let corner = corners[id % 6u];
    let uv = vec2f(f32(corner & 1u), f32(corner >> 1u)) - 0.5;
    let side = f32(face & 1u) - 0.5;
    let axes = array(vec3f(side, uv), vec3f(uv.x, side, uv.y), vec3f(uv, side));
    let camera = view.orbit;
    let light = array(0.85, 0.63, 0.45, 1.0, 0.71, 0.91);
    if view.eye.w > 0 {
        let d = block.xyz + axes[face / 2u] * block.w - view.eye.xyz;
        let r = view.rotation;
        let forward = dot(d.xz, r.xy);
        let right = dot(d.xz, vec2f(-r.y, r.x));
        let up = d.y*r.z - forward*r.w;
        let depth = forward*r.z + d.y*r.w;
        return Vertex(vec4f(vec2f(right*camera.z/camera.w, up)*1.428148, depth-0.04, depth), tint * light[face],
            vec3f(uv,select(0.,view.selection.w,all(floor(block.xyz)==view.selection.xyz))));
    }
    let p = block.xyz + axes[face / 2u] * block.w - vec3f(0, 3.5, 0);
    // Orthographic orbit. Larger camera-space z is nearer, WebGPU depth is 0..1.
    let x = dot(p.xz, vec2f(camera.x, -camera.y));
    let z = dot(p.xz, camera.yx);
    let y = p.y * 0.8660254 - z * 0.5;
    let depth = p.y * 0.5 + z * 0.8660254;
    return Vertex(vec4f(vec2f(x, y) * camera.zw, 0.5 - depth / 40.0, 1),
                  tint * light[face], vec3f(0));
}

@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let edge = max(abs(in.edge.x),abs(in.edge.y));
    if in.edge.z > 0 && edge > 0.478 { return vec4f(1,0.95,0.72,1); }
    return vec4f(in.color, 1);
}
