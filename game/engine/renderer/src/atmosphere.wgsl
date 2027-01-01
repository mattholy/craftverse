// Shared by the sky pass and the terrain fade. The same view ray must
// produce the same colour at the far edge, including clouds and sunsets.
fn sky_color(ray: vec3f, time: vec4f, camera: vec4f) -> vec4f {
    // No celestial background beyond a sealed world's finite draw distance.
    // Both the sky pass and the outer LOD fade must use the same clear value.
    if time.w < 0. { return vec4f(0.,0.,0.,1.); }
    let day = time.x;
    let rain = time.y;
    let angle = time.z * 6.2831853;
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
        let row = select(1+i32(time.w),0,facing>=0.);
        let texel = textureLoad(atlas,vec2i(uv*32.)+vec2i(0,row*32),0);
        // Some packs use black borders for additive compositing.
        color = max(color,texel.rgb*texel.a);
    }
    let delta = camera.w;
    if ray.y*delta>0. && textureDimensions(atlas).y==2336u {
        let d=delta/ray.y;
        let drift=vec2f(cos(angle)-1.,sin(angle))*420.;
        let uvCloud=vec2i(floor((ray.xz*d+camera.yz+drift)/48.)) & vec2i(255);
        let sample=textureLoad(atlas,vec2i(uvCloud.x%32,288+uvCloud.y*8+uvCloud.x/32),0);
        let cloud=mix(vec3f(.085,.106,.18),mix(vec3f(.98,.99,1.),vec3f(1.,.74,.58),twilight),day);
        color=mix(color,cloud,sample.a*sample.r*.82*(1.-smoothstep(9000.,24000.,d)));
    }
    return vec4f(mix(color,vec3f(.43,.51,.58)*(.36+day),rain*.72),1.);
}
