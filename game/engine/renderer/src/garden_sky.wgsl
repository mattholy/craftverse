struct Sky {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}
@group(0) @binding(0) var<uniform> time: vec4f;
@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let uv = vec2f(f32(id & 1u), f32(id >> 1u)) * 2.0;
    return Sky(vec4f(uv * 2 - 1, 0, 1), uv);
}
@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    let p = floor(in.uv * vec2f(320,180));
    let day = mix(vec3f(1,0.86,0.66),vec3f(0.23,0.57,0.75),in.uv.y);
    let stars = select(0.,0.6,fract(sin(dot(p,vec2f(12.98,78.23)))*453.2)>0.998);
    let night = mix(vec3f(0.33,0.24,0.43),vec3f(0.025,0.055,0.16),in.uv.y) + stars;
    var color = mix(night,day,time.x);
    let sun = distance(p,vec2f(241,125));
    color += vec3f(0.19,0.12,0.06)*max(0.,1.-sun/43.);
    if sun < 11 {color = mix(vec3f(0.83,0.92,1.),vec3f(1.,0.95,0.71),time.x);}
    if time.y > 0. {return vec4f(color,1);}
    for (var i = 0; i < 3; i++) {
        let k = f32(i);
        let ridge = 67.-k*17. + floor(9.*sin(p.x*0.064+k*1.7)+3.*cos(p.x*0.16+2.*k));
        if p.y < ridge {
            color = mix(vec3f(0.16,0.18,0.34),vec3f(0.48,0.69,0.71),time.x)*(1.-0.18*k);
        }
    }
    return vec4f(color,1);
}
