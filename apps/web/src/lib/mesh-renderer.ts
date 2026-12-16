import gsap from "gsap"

import pbrFrag from "@/components/shaders/mesh-pbr.frag?raw"
import pbrVert from "@/components/shaders/mesh-pbr.vert?raw"
import starsFrag from "@/components/shaders/stars.frag?raw"
import starsVert from "@/components/shaders/stars.vert?raw"
import type { MeshGeometry } from "@/lib/mesh3d"

export interface MeshSceneTransform {
  rotX: number
  rotY: number
  rotZ: number
  posX: number
  posY: number
  posZ: number
  camDist: number
  scroll: number
}

interface MountMeshOptions {
  canvas: HTMLCanvasElement
  geometry: MeshGeometry
  theme: 0 | 1 // uTheme shader enum: 0 = hero sculpture, 1 = astronaut
  clearColor: [number, number, number]
  withStars?: boolean
  staticFrame?: boolean
  getTransform: (elapsed: number) => MeshSceneTransform
  onReady?: () => void
}

function compileShader(gl: WebGLRenderingContext, type: number, src: string): WebGLShader | null {
  const sh = gl.createShader(type)
  if (!sh) return null
  gl.shaderSource(sh, src)
  gl.compileShader(sh)
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    gl.deleteShader(sh)
    return null
  }
  return sh
}

function linkProgram(gl: WebGLRenderingContext, vsSrc: string, fsSrc: string): WebGLProgram | null {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc)
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc)
  if (!vs || !fs) {
    if (vs) gl.deleteShader(vs)
    if (fs) gl.deleteShader(fs)
    return null
  }
  const prog = gl.createProgram()
  if (!prog) return null
  gl.attachShader(prog, vs)
  gl.attachShader(prog, fs)
  gl.linkProgram(prog)
  gl.deleteShader(vs)
  gl.deleteShader(fs)
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    gl.deleteProgram(prog)
    return null
  }
  return prog
}

function makePerspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1 / Math.tan(fovRad * 0.5)
  const nf = 1 / (near - far)
  return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) * nf, -1, 0, 0, 2 * far * near * nf, 0])
}

function makeViewMatrix(camZ: number): Float32Array {
  return new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, -camZ, 1])
}

function mulMat4(a: Float32Array, b: Float32Array): Float32Array {
  const out = new Float32Array(16)
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      out[c * 4 + r] =
        a[0 * 4 + r]! * b[c * 4 + 0]! +
        a[1 * 4 + r]! * b[c * 4 + 1]! +
        a[2 * 4 + r]! * b[c * 4 + 2]! +
        a[3 * 4 + r]! * b[c * 4 + 3]!
    }
  }
  return out
}

function makeModelAndNormal(t: MeshSceneTransform): { model: Float32Array; normalMat: Float32Array } {
  const cx = Math.cos(t.rotX),
    sx = Math.sin(t.rotX)
  const cy = Math.cos(t.rotY),
    sy = Math.sin(t.rotY)
  const cz = Math.cos(t.rotZ),
    sz = Math.sin(t.rotZ)

  // R = Ry * Rx * Rz in column-major order for WebGL1 uniformMatrix4fv (transpose must be false).
  const m00 = cy * cz + sy * sx * sz
  const m10 = cx * sz
  const m20 = -sy * cz + cy * sx * sz

  const m01 = -cy * sz + sy * sx * cz
  const m11 = cx * cz
  const m21 = sy * sz + cy * sx * cz

  const m02 = sy * cx
  const m12 = -sx
  const m22 = cy * cx

  const model = new Float32Array([m00, m10, m20, 0, m01, m11, m21, 0, m02, m12, m22, 0, t.posX, t.posY, t.posZ, 1])

  const normalMat = new Float32Array([m00, m10, m20, m01, m11, m21, m02, m12, m22])

  return { model, normalMat }
}

function buildStarBuffers(count: number) {
  const pos = new Float32Array(count * 3)
  const size = new Float32Array(count)
  const tint = new Float32Array(count)
  let s = 4201
  function rand() {
    s = (s * 16807) % 2147483647
    return (s - 1) / 2147483646
  }
  for (let i = 0; i < count; i++) {
    pos[i * 3] = (rand() - 0.5) * 20
    pos[i * 3 + 1] = (rand() - 0.5) * 16
    pos[i * 3 + 2] = -2.2 - rand() * 11
    size[i] = 1.2 + rand() * 2.4
    tint[i] = rand()
  }
  return { pos, size, tint }
}

export function mountMeshScene(opts: MountMeshOptions): () => void {
  const { canvas, geometry, theme, clearColor, withStars = false, staticFrame = false, getTransform, onReady } = opts
  const gl = canvas.getContext("webgl", {
    alpha: false,
    antialias: true,
    depth: true,
    stencil: false,
    powerPreference: "high-performance",
  })
  if (!gl) return () => {}

  const meshProg = linkProgram(gl, pbrVert, pbrFrag)
  if (!meshProg) return () => {}

  const starProg = withStars ? linkProgram(gl, starsVert, starsFrag) : null

  const vbo = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo)
  gl.bufferData(gl.ARRAY_BUFFER, geometry.vertices, gl.STATIC_DRAW)

  const ibo = gl.createBuffer()
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo)
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, geometry.indices, gl.STATIC_DRAW)

  const mLoc = {
    aPos: gl.getAttribLocation(meshProg, "aPos"),
    aNrm: gl.getAttribLocation(meshProg, "aNrm"),
    aMat: gl.getAttribLocation(meshProg, "aMat"),
    uModel: gl.getUniformLocation(meshProg, "uModel"),
    uViewProj: gl.getUniformLocation(meshProg, "uViewProj"),
    uNormalMat: gl.getUniformLocation(meshProg, "uNormalMat"),
    uCamPos: gl.getUniformLocation(meshProg, "uCamPos"),
    uTheme: gl.getUniformLocation(meshProg, "uTheme"),
  }

  const STAR_COUNT = 460
  let starPosBuf: WebGLBuffer | null = null
  let starSizeBuf: WebGLBuffer | null = null
  let starTintBuf: WebGLBuffer | null = null
  let sLoc: {
    aStarPos: number
    aStarSize: number
    aStarTint: number
    uViewProj: WebGLUniformLocation | null
    uTime: WebGLUniformLocation | null
    uScroll: WebGLUniformLocation | null
  } | null = null

  if (starProg) {
    const stars = buildStarBuffers(STAR_COUNT)
    starPosBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, starPosBuf)
    gl.bufferData(gl.ARRAY_BUFFER, stars.pos, gl.STATIC_DRAW)

    starSizeBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, starSizeBuf)
    gl.bufferData(gl.ARRAY_BUFFER, stars.size, gl.STATIC_DRAW)

    starTintBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, starTintBuf)
    gl.bufferData(gl.ARRAY_BUFFER, stars.tint, gl.STATIC_DRAW)

    sLoc = {
      aStarPos: gl.getAttribLocation(starProg, "aStarPos"),
      aStarSize: gl.getAttribLocation(starProg, "aStarSize"),
      aStarTint: gl.getAttribLocation(starProg, "aStarTint"),
      uViewProj: gl.getUniformLocation(starProg, "uViewProj"),
      uTime: gl.getUniformLocation(starProg, "uTime"),
      uScroll: gl.getUniformLocation(starProg, "uScroll"),
    }
  }

  let visible = true
  let elapsed = 0

  function resize() {
    if (!gl) return
    const rect = canvas.getBoundingClientRect()
    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    const w = Math.max(1, Math.round(rect.width * dpr))
    const h = Math.max(1, Math.round(rect.height * dpr))
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
      gl.viewport(0, 0, w, h)
    }
  }

  function draw() {
    if (!gl) return
    resize()
    const tr = getTransform(elapsed)
    const aspect = canvas.width / Math.max(canvas.height, 1)
    const proj = makePerspective(0.68, aspect, 0.1, 40)
    const view = makeViewMatrix(tr.camDist)
    const viewProj = mulMat4(proj, view)

    gl.clearColor(clearColor[0], clearColor[1], clearColor[2], 1)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)

    if (starProg && sLoc && starPosBuf && starSizeBuf && starTintBuf) {
      gl.disable(gl.DEPTH_TEST)
      gl.enable(gl.BLEND)
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE)
      gl.useProgram(starProg)

      gl.bindBuffer(gl.ARRAY_BUFFER, starPosBuf)
      gl.enableVertexAttribArray(sLoc.aStarPos)
      gl.vertexAttribPointer(sLoc.aStarPos, 3, gl.FLOAT, false, 0, 0)

      gl.bindBuffer(gl.ARRAY_BUFFER, starSizeBuf)
      gl.enableVertexAttribArray(sLoc.aStarSize)
      gl.vertexAttribPointer(sLoc.aStarSize, 1, gl.FLOAT, false, 0, 0)

      gl.bindBuffer(gl.ARRAY_BUFFER, starTintBuf)
      gl.enableVertexAttribArray(sLoc.aStarTint)
      gl.vertexAttribPointer(sLoc.aStarTint, 1, gl.FLOAT, false, 0, 0)

      gl.uniformMatrix4fv(sLoc.uViewProj, false, viewProj)
      gl.uniform1f(sLoc.uTime, elapsed)
      gl.uniform1f(sLoc.uScroll, tr.scroll)
      gl.drawArrays(gl.POINTS, 0, STAR_COUNT)
      gl.disable(gl.BLEND)
    }

    gl.enable(gl.DEPTH_TEST)
    gl.depthFunc(gl.LEQUAL)
    gl.useProgram(meshProg)

    gl.bindBuffer(gl.ARRAY_BUFFER, vbo)
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo)
    const stride = 7 * 4
    gl.enableVertexAttribArray(mLoc.aPos)
    gl.vertexAttribPointer(mLoc.aPos, 3, gl.FLOAT, false, stride, 0)
    gl.enableVertexAttribArray(mLoc.aNrm)
    gl.vertexAttribPointer(mLoc.aNrm, 3, gl.FLOAT, false, stride, 3 * 4)
    gl.enableVertexAttribArray(mLoc.aMat)
    gl.vertexAttribPointer(mLoc.aMat, 1, gl.FLOAT, false, stride, 6 * 4)

    const { model, normalMat } = makeModelAndNormal(tr)
    gl.uniformMatrix4fv(mLoc.uModel, false, model)
    gl.uniformMatrix4fv(mLoc.uViewProj, false, viewProj)
    gl.uniformMatrix3fv(mLoc.uNormalMat, false, normalMat)
    gl.uniform3f(mLoc.uCamPos, 0, 0, tr.camDist)
    gl.uniform1f(mLoc.uTheme, theme)

    gl.drawElements(gl.TRIANGLES, geometry.indices.length, gl.UNSIGNED_SHORT, 0)
  }

  function onTick(_time: number, deltaMs: number) {
    if (!visible || document.hidden) return
    elapsed += Math.min(deltaMs / 1000, 0.05)
    draw()
  }

  draw()
  onReady?.()
  if (!staticFrame) {
    gsap.ticker.add(onTick)
  }

  const io = staticFrame
    ? null
    : new IntersectionObserver(
        (entries) => {
          visible = Boolean(entries[0]?.isIntersecting)
        },
        { rootMargin: "200px" },
      )
  io?.observe(canvas)
  window.addEventListener("resize", resize, { passive: true })

  return () => {
    gsap.ticker.remove(onTick)
    io?.disconnect()
    window.removeEventListener("resize", resize)
    gl.deleteBuffer(vbo)
    gl.deleteBuffer(ibo)
    gl.deleteProgram(meshProg)
    if (starPosBuf) gl.deleteBuffer(starPosBuf)
    if (starSizeBuf) gl.deleteBuffer(starSizeBuf)
    if (starTintBuf) gl.deleteBuffer(starTintBuf)
    if (starProg) gl.deleteProgram(starProg)
  }
}
