import type { Replica } from './replica'
import { bloomStrength } from './serverVisuals'

// No terrain generator or world seed in the replica. Only draw approved cells.
export function view(canvas: HTMLCanvasElement) {
  const gl = canvas.getContext('webgl2', { antialias: true, alpha: false })
  if (!gl) throw new Error('cv:resource')
  const program = gl.createProgram()!
  const shader = (type: number, source: string, target = program) => {
    const shader = gl.createShader(type)!
    gl.shaderSource(shader, '#version 300 es\nprecision highp float;\n' + source)
    gl.compileShader(shader)
    gl.attachShader(target, shader)
    gl.deleteShader(shader)
  }
  shader(
    gl.VERTEX_SHADER,
    `
 layout(location=0)in vec3 origin;
 layout(location=1)in vec3 size;
 layout(location=2)in vec3 color;
 uniform vec3 eye,forward,right,up;
 uniform vec3 target;
 out vec3 tint;
 out vec2 uv;
 out float haze;
 void main(){
   int face=gl_VertexID/6;
   int idx=int[6](0,1,2,1,2,3)[gl_VertexID%6];
   uv=vec2(idx%2,idx/2);
   vec3 v=vec3(uv,float(face%2));
   if(face<2)v=v.zxy;
   else if(face<4)v=v.xzy;
   vec3 d=origin+size*v-eye;
   float z=dot(d,forward);
   gl_Position=vec4(dot(d,right)*0.78,dot(d,up)*1.39,z*1.001-0.075,z);
   tint=color*float[6](0.76,0.82,0.55,1.08,0.86,0.93)[face];
   if(all(equal(origin,target)))tint+=vec3(0.12,0.12,0.06);
   haze=smoothstep(10.,44.,length(d));
 }`,
  )
  shader(
    gl.FRAGMENT_SHADER,
    `
 in vec3 tint;in vec2 uv;in float haze;
 out vec4 pixel;
 void main(){
  vec2 edge=min(uv,1.-uv);
  float light=0.84+0.16*smoothstep(0.,0.022,min(edge.x,edge.y));
  pixel=vec4(mix(tint*light,vec3(0.66,0.84,0.94),haze),1.);
 }`,
  )
  gl.linkProgram(program)
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error('cv:resource')
  gl.useProgram(program)
  const buffer = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  for (let i = 0; i < 3; i++) {
    gl.enableVertexAttribArray(i)
    gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 36, i * 12)
    gl.vertexAttribDivisor(i, 1)
  }
  gl.enable(gl.DEPTH_TEST)
  const uniform = (name: string, v: number[]) =>
    gl.uniform3fv(gl.getUniformLocation(program, name), v)
  // The SDK currently allows one fixed color -> bloom -> glow pass. No
  // downloaded source reaches WebGL. Only allocate it for an enabled shader.
  const prepareBloom = () => {
    const effect = gl.createProgram()!
    shader(
      gl.VERTEX_SHADER,
      `
      out vec2 uv;
      void main(){
        uv=vec2((gl_VertexID<<1)&2,gl_VertexID&2);
        gl_Position=vec4(uv*2.-1.,0.,1.);
      }`,
      effect,
    )
    shader(
      gl.FRAGMENT_SHADER,
      `
      in vec2 uv;
      uniform sampler2D scene;
      uniform float strength;
      out vec4 pixel;
      void main(){
        vec3 base=textureLod(scene,uv,0.).rgb;
        vec3 glow=vec3(0.);
        for(int i=1;i<=4;i++){
          vec3 light=textureLod(scene,uv,float(i)).rgb;
          glow+=light*smoothstep(.55,.92,max(light.r,max(light.g,light.b)));
        }
        pixel=vec4(base+(1.-base)*glow*.24*strength,1.);
      }`,
      effect,
    )
    gl.linkProgram(effect)
    if (!gl.getProgramParameter(effect, gl.LINK_STATUS)) throw new Error('cv:resource')
    const texture = gl.createTexture()
    gl.bindTexture(gl.TEXTURE_2D, texture)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    // The canvas has no alpha channel. Copying RGB into an RGBA texture
    // would leave the post-processing pass sampling an empty scene.
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGB,
      canvas.width,
      canvas.height,
      0,
      gl.RGB,
      gl.UNSIGNED_BYTE,
      null,
    )
    return { effect, strength: gl.getUniformLocation(effect, 'strength') }
  }
  let bloom: ReturnType<typeof prepareBloom> | undefined
  return (game: Replica) => {
    const p = game.pose.value
    if (!p) return
    const data: number[] = []
    function box(x: number, y: number, z: number, w: number, h: number, d: number, rgb: number) {
      data.push(
        x,
        y,
        z,
        w,
        h,
        d,
        ((rgb >> 16) & 255) / 255,
        ((rgb >> 8) & 255) / 255,
        (rgb & 255) / 255,
      )
    }
    for (const [x, y, z, c] of game.far.value) box(x! - 2, y! - 8, z! - 2, 4, 9, 4, c!)
    for (const [key, [x, y, z, c]] of game.tiles.value) {
      const parts = game.models.value.get(key)
      if (!parts) {
        box(x!, y!, z!, 1, 1, 1, c!)
        continue
      }
      for (const [x0, y0, z0, x1, y1, z1] of parts) {
        box(
          x! + x0 / 16,
          y! + y0 / 16,
          z! + z0 / 16,
          (x1 - x0) / 16,
          (y1 - y0) / 16,
          (z1 - z0) / 16,
          c!,
        )
      }
    }
    for (const [[x, y, z], color] of game.falling.value) box(x, y, z, 1, 1, 1, color)
    for (const [[x, y, z], color] of game.drops.value) box(x, y, z, 0.25, 0.25, 0.25, color)
    for (const [[x, y, z], color, hp] of game.mobs.value) {
      box(x + 0.1, y + 0.2, z + 0.1, 0.8, 0.5, 0.8, color)
      box(x + 0.25, y + 0.5, z + 0.48, 0.5, 0.5, 0.5, color)
      box(x + 0.1, y + 1.1, z + 0.4, Math.min(0.8, hp * 0.07), 0.04, 0.04, 0x7dde86)
    }
    for (const [[x, y, z], level, elapsed] of game.devices.value) {
      if (level || elapsed)
        box(x + 0.2, y + 1, z + 0.2, 0.6, 0.06, 0.6, level ? 0xff4141 : 0xffc752)
    }
    for (const peer of p.peers) {
      const [x, y, z, a] = peer as [number, number, number, number]
      if (Math.hypot(x - p.eye[0], y - p.eye[1], z - p.eye[2]) < 0.6) continue
      box(x - 0.27, y - 1.55, z - 0.22, 0.54, 1, 0.44, 0x2989bf)
      box(x - 0.3, y - 0.55, z - 0.3, 0.6, 0.6, 0.6, 0xfbd6aa)
      box(
        x - 0.08 + 0.28 * Math.cos(a),
        y - 0.28,
        z - 0.08 + 0.28 * Math.sin(a),
        0.16,
        0.16,
        0.16,
        0x162443,
      )
    }
    const c = Math.cos(game.yaw),
      s = Math.sin(game.yaw),
      cp = Math.cos(game.pitch),
      sp = Math.sin(game.pitch)
    uniform('eye', p.eye)
    uniform('forward', [c * cp, sp, s * cp])
    uniform('right', [-s, 0, c])
    uniform('up', [-c * sp, cp, -s * sp])
    uniform('target', p.target.length === 6 ? p.target.slice(0, 3) : [1e10, 0, 0])
    if (game.weather.value?.night) gl.clearColor(0.08, 0.12, 0.24, 1)
    else if (game.weather.value?.rain) gl.clearColor(0.39, 0.45, 0.5, 1)
    else gl.clearColor(0.52, 0.73, 0.88, 1)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW)
    gl.drawArraysInstanced(gl.TRIANGLES, 0, 36, data.length / 9)
    const strength = bloomStrength(game)
    if (strength) {
      bloom ??= prepareBloom()
      gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 0, 0, canvas.width, canvas.height)
      gl.generateMipmap(gl.TEXTURE_2D)
      gl.disable(gl.DEPTH_TEST)
      gl.useProgram(bloom.effect)
      gl.uniform1f(bloom.strength, strength)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
      gl.useProgram(program)
      gl.enable(gl.DEPTH_TEST)
    }
  }
}
