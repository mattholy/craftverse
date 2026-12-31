struct Sky {
    @builtin(position) position: vec4f,
    @location(0) screen: vec2f,
}
struct Atmosphere {
    time: vec4f,
    rotation: vec4f,
    camera: vec4f,
}
@group(0) @binding(0) var<uniform> sky: Atmosphere;
@group(1) @binding(0) var atlas: texture_2d<f32>;

@vertex fn vertex(@builtin(vertex_index) id: u32) -> Sky {
    let p = vec2f(f32(id & 1u), f32(id >> 1u)) * 4. - 1.;
    return Sky(vec4f(p, 0, 1), p);
}

// Invert the 70-degree projection in play.wgsl. Translation only moves clouds.
fn world_ray(screen: vec2f) -> vec3f {
    let r = sky.rotation;
    let p = screen * vec2f(sky.camera.x, 1.) / 1.428148;
    let xz = (r.z - p.y*r.w)*r.xy + p.x*vec2f(-r.y,r.x);
    return normalize(vec3f(xz.x, r.w + p.y*r.z, xz.y));
}

@fragment fn fragment(in: Sky) -> @location(0) vec4f {
    let ray = world_ray(in.screen);
    let day = sky.time.x;
    let rain = sky.time.y;
    let angle = sky.time.z * 6.2831853;
    let axis = vec3f(0.,.932327,.361615);
    let sun = vec3f(cos(angle),0.,0.) + axis*sin(angle);
    let facing = dot(ray,sun);
    let twilight = (1.-smoothstep(.02,.31,abs(sun.y)))*(1.-rain);
    let horizon = mix(vec3f(.10,.135,.23),vec3f(.79,.89,1.),day);
    let upper = mix(vec3f(.009,.016,.063),vec3f(.16,.43,.82),day);
    let warm = vec3f(1.,.51,.27);
    let sunset = mix(horizon,warm,twilight*(.31+.68*max(0.,facing)));
    var color = mix(sunset,upper,pow(clamp(ray.y,0.,1.),.56));
    let sign_body = select(-1.,1.,facing>=0.);
    let tangent = axis*cos(angle)-vec3f(sin(angle),0.,0.);
    let side = cross(sun,tangent);
    let plane = vec2f(dot(ray,side),-sign_body*dot(ray,tangent))/max(abs(facing),.01);
    let uv = plane/select(.23,.38,facing>=0.)+.5;
    let glow = mix(vec3f(.28,.41,.73),mix(vec3f(1.,.92,.63),warm,twilight),step(0.,facing));
    color += glow * (.19*pow(abs(facing),22.)+.37*pow(abs(facing),290.));
    if all(uv>=vec2f(0)) && all(uv<vec2f(1)) && textureDimensions(atlas).x==32u {
        let row = select(1+i32(sky.time.w),0,facing>=0.);
        let texel = textureLoad(atlas,vec2i(uv*32.)+vec2i(0,row*32),0);
        // Some packs use black borders for additive compositing.
        color = max(color,texel.rgb*texel.a);
    }
    let delta = sky.camera.w;
    if ray.y*delta>0. && textureDimensions(atlas).y==2336u {
        let d=delta/ray.y;
        let drift=vec2f(cos(angle)-1.,sin(angle))*420.;
        let uvCloud=vec2i(floor((ray.xz*d+sky.camera.yz+drift)/48.)) & vec2i(255);
        let sample=textureLoad(atlas,vec2i(uvCloud.x%32,288+uvCloud.y*8+uvCloud.x/32),0);
        let cloud=mix(vec3f(.085,.106,.18),mix(vec3f(.98,.99,1.),vec3f(1.,.74,.58),twilight),day);
        color=mix(color,cloud,sample.a*sample.r*.82*(1.-smoothstep(9000.,24000.,d)));
    }
    return vec4f(mix(color,vec3f(.43,.51,.58)*(.36+day),rain*.72),1.);
}
