@group(0) @binding(0) var scene: texture_2d<f32>;
override strength: f32 = 1.0;

@vertex fn vertex(@builtin(vertex_index) id:u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32(id & 1u), f32(id >> 1u));
    return vec4f(uv * 4 - 1,0,1);
}

@fragment fn fragment(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    let last = vec2i(textureDimensions(scene)) - 1;
    let base = textureLoad(scene,p,0).rgb;
    var glow = vec3f(0.);
    // A small fixed kernel over highlights. Clamp samples at screen edges.
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let q = clamp(p + vec2i(x,y)*5,vec2i(0),last);
            let color = textureLoad(scene,q,0).rgb;
            let bright = smoothstep(0.72,0.95,dot(color,vec3f(0.35,0.55,0.1)));
            glow += color * bright * exp(-0.15*f32(x*x+y*y));
        }
    }
    return vec4f(base + glow * 0.045 * strength,1);
}
