struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}
@group(0) @binding(0) var<uniform> camera: vec4f;
@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f,
                  @location(2) ao: vec4f) -> Vertex {
    let face = u32(block.w);
    let corner = array(0u,1u,3u,0u,3u,2u)[id];
    let uv = vec2f(f32(corner & 1u), f32(corner >> 1u)) - 0.5;
    let side = 0.5 - f32(face & 1u);
    let offset = array(vec3f(side,uv),vec3f(uv.x,side,uv.y),vec3f(uv,side))[face/2u];
    if camera.w < 0. {
        let delta = block.xyz + offset - camera.xyz;
        let depth = -delta.z;
        return Vertex(vec4f(delta.x * 0.84375,delta.y * 1.5,depth - 0.25,depth),tint*ao[corner]);
    }
    let p = block.xyz + offset - vec3f(7.5,4.1,7.5);
    let x = dot(p.xz,vec2f(camera.x,-camera.y));
    let z = dot(p.xz,camera.yx);
    let y = p.y * 0.8660254 - z * 0.5;
    let depth = p.y * 0.5 + z * 0.8660254;
    return Vertex(vec4f(vec2f(x,y)*camera.zw,0.5-depth/40.0,1),tint*ao[corner]);
}
@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    return vec4f(in.color,1);
}
