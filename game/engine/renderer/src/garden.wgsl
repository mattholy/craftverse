struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}
@group(0) @binding(0) var<uniform> camera: vec4f;
@vertex fn vertex(@builtin(vertex_index) id: u32,
                  @location(0) block: vec4f, @location(1) tint: vec3f,
                  @location(2) ao: vec4f) -> Vertex {
    let face = u32(max(0.,block.w));
    let corner = array(0u,1u,3u,0u,3u,2u)[id];
    let uv = vec2f(f32(corner & 1u), f32(corner >> 1u)) - 0.5;
    let side = 0.5 - f32(face & 1u);
    let offset = array(vec3f(side,uv),vec3f(uv.x,side,uv.y),vec3f(uv,side))[face/2u];
    if camera.w < 0. {
        var delta = block.xyz + offset - camera.xyz;
        var color = tint*ao[corner];
        // Negative face tags encode terrain pitch. The last four values are corner heights.
        if block.w < 0. {
            let local = (uv+0.5)*vec2f(-block.w,block.w);
            delta = block.xyz + vec3f(local.x,ao[corner],local.y) - camera.xyz;
            let lit = mix(tint,vec3f(0.66,0.78,0.88),clamp(-delta.z/11500.,0.,0.65));
            color = lit * mix(vec3f(0.13,0.21,0.4),vec3f(1.),-camera.w-1.);
        }
        let depth = -delta.z;
        return Vertex(vec4f(delta.x * 0.84375,delta.y * 1.5,depth - 0.25,depth),color);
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
