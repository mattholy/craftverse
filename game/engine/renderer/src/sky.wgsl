struct Sky {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let uv = vec2f(f32(id & 1u), f32(id >> 1u)) * 2.0;
    return Sky(vec4f(uv * 2 - 1, 0, 1), uv);
}

fn cloud(p: vec2f) -> bool {
    return (abs(p.x) < 23 && abs(p.y) < 2) ||
           (abs(p.x + 4) < 12 && p.y >= 2 && p.y < 5) ||
           (abs(p.x + 6) < 6 && p.y >= 5 && p.y < 8);
}

@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    // Quantize in height units so the sun stays round at all aspect ratios.
    let scale = vec2f(abs(dpdy(in.uv.y) / dpdx(in.uv.x)), 1) * 120;
    let p = floor(in.uv * scale);
    let sun = distance(p, floor(scale * vec2f(0.79, 0.71)));
    let dusk = mix(vec3f(1,0.62,0.42), vec3f(0.14,0.24,0.46), smoothstep(0.19,1.12,p.y / 120));
    var color = dusk + vec3f(0.32,0.16,0.03) * max(0,1-sun/48);
    if sun < 10 { color = vec3f(1,0.91,0.62); }
    if cloud(p - floor(scale * vec2f(0.18,0.62))) ||
       cloud(p - floor(scale * vec2f(0.91,0.52))) ||
       cloud(p - floor(scale * vec2f(0.04,0.44))) {
        color = mix(color,vec3f(1,0.8,0.61),0.62);
    }
    let ridge = 27 + floor(5*sin(p.x*0.08) + 3*cos(p.x*0.16));
    if p.y < ridge { color = vec3f(0.54,0.37,0.49); }
    if p.y < 19 + floor(5*cos(p.x*0.12)) { color = vec3f(0.32,0.29,0.44); }
    if p.y < 12 { color = vec3f(0.18,0.23,0.36); }
    return vec4f(color,1);
}
