struct Sky {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let uv = vec2f(f32(id & 1u), f32(id >> 1u)) * 2.0;
    return Sky(vec4f(uv * 2 - 1, 0, 1), uv);
}
@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    return vec4f(mix(vec3f(1.,0.84,0.65),vec3f(0.26,0.61,0.85),smoothstep(0.12,1.,in.uv.y)),1.);
}
