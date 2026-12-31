struct Sky {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let uv = vec2f(f32(id & 1u), f32(id >> 1u)) * 2.0;
    return Sky(vec4f(uv * 2 - 1, 0, 1), uv);
}
@group(0) @binding(0) var<uniform> sky: vec4f;
@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    let t=smoothstep(0.12,1.,in.uv.y);
    let air=mix(vec3f(1.,0.84,0.65),vec3f(0.26,0.61,0.85),t);
    let dark=mix(vec3f(.09,.12,.22),vec3f(.012,.024,.08),t);
    let day=mix(air,vec3f(.43,.51,.58),sky.y*.75);
    let sun=vec2f(.1+.8*fract(2.*sky.z),.24+.57*abs(sin(6.283185*sky.z)));
    let disk=1.-smoothstep(.021,.024,length((in.uv-sun)*vec2f(abs(dpdy(in.uv.y)/dpdx(in.uv.x)),1.)));
    let glow=mix(vec3f(1.,.89,.56),vec3f(.75,.82,1.),step(.5,sky.z));
    return vec4f(mix(mix(dark,day,sky.x),glow,disk*(1.-sky.y*.85)),1.);
}
