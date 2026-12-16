import { PauseIcon, PlayIcon } from "@phosphor-icons/react"
import { cn } from "cn"
import { gsap } from "gsap"
import { useEffect, useRef, useState } from "react"

import { useTranslation } from "react-i18next"

import monolithFrag from "@/components/shaders/monolith.frag?raw"
import monolithVert from "@/components/shaders/monolith.vert?raw"
import particlesFrag from "@/components/shaders/particles.frag?raw"
import particlesVert from "@/components/shaders/particles.vert?raw"
import { Button } from "@/components/ui/button"
import { selectResolvedTheme, usePreferencesStore } from "@/stores/preferences"

import { sceneState } from "./scene-state"

const PARTICLE_COUNT = 380

function createShader(gl: WebGLRenderingContext, type: number, src: string): WebGLShader | null {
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

function createProgram(gl: WebGLRenderingContext, vsSrc: string, fsSrc: string): WebGLProgram | null {
  const vs = createShader(gl, gl.VERTEX_SHADER, vsSrc)
  const fs = createShader(gl, gl.FRAGMENT_SHADER, fsSrc)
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

function buildParticleSeeds(count: number): { seeds: Float32Array; kinds: Float32Array } {
  const seeds = new Float32Array(count * 3)
  const kinds = new Float32Array(count)
  let s = 1337
  function rand() {
    s = (s * 16807) % 2147483647
    return (s - 1) / 2147483646
  }
  for (let i = 0; i < count; i++) {
    seeds[i * 3] = rand() * Math.PI * 2
    seeds[i * 3 + 1] = rand()
    seeds[i * 3 + 2] = rand()
    kinds[i] = rand()
  }
  return { seeds, kinds }
}

function activateProgram(gl: WebGLRenderingContext, program: WebGLProgram | null) {
  gl.useProgram(program)
}

export function SceneBackdrop() {
  const { t } = useTranslation()
  const resolved = usePreferencesStore(selectResolvedTheme)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const pausedRef = useRef(false)
  const dirtyRef = useRef(true)
  const [live, setLive] = useState(false)
  const [paused, setPaused] = useState(false)

  useEffect(() => {
    const target = resolved === "light" ? 1 : 0
    const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches
    if (reduceMotion) {
      sceneState.light = target
      dirtyRef.current = true
      return
    }
    const tween = gsap.to(sceneState, {
      light: target,
      duration: 0.42,
      ease: "power2.out",
      overwrite: "auto",
      onUpdate: () => {
        dirtyRef.current = true
      },
    })
    return () => {
      tween.kill()
    }
  }, [resolved])

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return

    sceneState.light = selectResolvedTheme(usePreferencesStore.getState()) === "light" ? 1 : 0
    dirtyRef.current = true

    const gl = canvas.getContext("webgl", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      powerPreference: "high-performance",
      preserveDrawingBuffer: false,
    })
    if (!gl) return

    const monoProg = createProgram(gl, monolithVert, monolithFrag)
    const partProg = createProgram(gl, particlesVert, particlesFrag)
    if (!monoProg || !partProg) {
      if (monoProg) gl.deleteProgram(monoProg)
      if (partProg) gl.deleteProgram(partProg)
      return
    }

    const quadBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, quadBuf)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW)

    const { seeds, kinds } = buildParticleSeeds(PARTICLE_COUNT)
    const seedBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, seedBuf)
    gl.bufferData(gl.ARRAY_BUFFER, seeds, gl.STATIC_DRAW)

    const kindBuf = gl.createBuffer()
    gl.bindBuffer(gl.ARRAY_BUFFER, kindBuf)
    gl.bufferData(gl.ARRAY_BUFFER, kinds, gl.STATIC_DRAW)

    const monoLoc = {
      aPos: gl.getAttribLocation(monoProg, "aPos"),
      uRes: gl.getUniformLocation(monoProg, "uRes"),
      uTime: gl.getUniformLocation(monoProg, "uTime"),
      uPtr: gl.getUniformLocation(monoProg, "uPtr"),
      uCamYaw: gl.getUniformLocation(monoProg, "uCamYaw"),
      uCamPitch: gl.getUniformLocation(monoProg, "uCamPitch"),
      uCamDist: gl.getUniformLocation(monoProg, "uCamDist"),
      uOffset: gl.getUniformLocation(monoProg, "uOffset"),
      uExplode: gl.getUniformLocation(monoProg, "uExplode"),
      uFocusLayer: gl.getUniformLocation(monoProg, "uFocusLayer"),
      uCellMorph: gl.getUniformLocation(monoProg, "uCellMorph"),
      uRingSpin: gl.getUniformLocation(monoProg, "uRingSpin"),
      uDim: gl.getUniformLocation(monoProg, "uDim"),
      uPulse: gl.getUniformLocation(monoProg, "uPulse"),
      uLight: gl.getUniformLocation(monoProg, "uLight"),
    }

    const partLoc = {
      aSeed: gl.getAttribLocation(partProg, "aSeed"),
      aKind: gl.getAttribLocation(partProg, "aKind"),
      uRes: gl.getUniformLocation(partProg, "uRes"),
      uTime: gl.getUniformLocation(partProg, "uTime"),
      uPtr: gl.getUniformLocation(partProg, "uPtr"),
      uCamYaw: gl.getUniformLocation(partProg, "uCamYaw"),
      uCamPitch: gl.getUniformLocation(partProg, "uCamPitch"),
      uCamDist: gl.getUniformLocation(partProg, "uCamDist"),
      uOffset: gl.getUniformLocation(partProg, "uOffset"),
      uExplode: gl.getUniformLocation(partProg, "uExplode"),
      uDim: gl.getUniformLocation(partProg, "uDim"),
      uLight: gl.getUniformLocation(partProg, "uLight"),
    }

    // Smooth GSAP quickTo cursor inertia (per gsap-performance skill)
    const ptr = { x: 0, y: 0 }
    const ptrXTo = gsap.quickTo(ptr, "x", { duration: 0.75, ease: "power3.out" })
    const ptrYTo = gsap.quickTo(ptr, "y", { duration: 0.75, ease: "power3.out" })

    function onPointerMove(e: PointerEvent) {
      if (e.pointerType !== "mouse") return
      const nx = (e.clientX / Math.max(window.innerWidth, 1) - 0.5) * 2
      const ny = (e.clientY / Math.max(window.innerHeight, 1) - 0.5) * 2
      ptrXTo(nx)
      ptrYTo(ny)
    }

    function resize() {
      if (!canvas || !gl) return
      const isPhone = window.innerWidth < 640
      const dpr = Math.min(window.devicePixelRatio || 1, isPhone ? 1.0 : 1.35)
      const w = Math.max(1, Math.round(window.innerWidth * dpr * (isPhone ? 0.7 : 0.85)))
      const h = Math.max(1, Math.round(window.innerHeight * dpr * (isPhone ? 0.7 : 0.85)))
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w
        canvas.height = h
        gl.viewport(0, 0, w, h)
        dirtyRef.current = true
      }
    }

    let elapsed = 0
    let lastTs = performance.now()
    let rafId = 0

    function render(now: number) {
      if (!gl || !canvas) return
      const dt = Math.min((now - lastTs) / 1000, 0.05)
      lastTs = now

      const shouldDraw = !document.hidden && (!pausedRef.current || dirtyRef.current)
      if (shouldDraw) {
        if (!pausedRef.current) {
          elapsed += dt
        }
        dirtyRef.current = false
        resize()

        // Pass 1: PBR raymarched 5-layer monolith + orbital rings + Terminal Cell floor
        gl.disable(gl.BLEND)
        activateProgram(gl, monoProg)
        gl.bindBuffer(gl.ARRAY_BUFFER, quadBuf)
        gl.enableVertexAttribArray(monoLoc.aPos)
        gl.vertexAttribPointer(monoLoc.aPos, 2, gl.FLOAT, false, 0, 0)

        gl.uniform2f(monoLoc.uRes, canvas.width, canvas.height)
        gl.uniform1f(monoLoc.uTime, elapsed)
        gl.uniform2f(monoLoc.uPtr, ptr.x, ptr.y)
        gl.uniform1f(monoLoc.uCamYaw, sceneState.camYaw)
        gl.uniform1f(monoLoc.uCamPitch, sceneState.camPitch)
        gl.uniform1f(monoLoc.uCamDist, sceneState.camDist)
        gl.uniform2f(monoLoc.uOffset, sceneState.offsetX, sceneState.offsetY)
        gl.uniform1f(monoLoc.uExplode, sceneState.explode)
        gl.uniform1f(monoLoc.uFocusLayer, sceneState.focusLayer)
        gl.uniform1f(monoLoc.uCellMorph, sceneState.cellMorph)
        gl.uniform1f(monoLoc.uRingSpin, sceneState.ringSpin)
        gl.uniform1f(monoLoc.uDim, sceneState.dim)
        gl.uniform1f(monoLoc.uPulse, sceneState.pulse)
        gl.uniform1f(monoLoc.uLight, sceneState.light)
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4)

        // Pass 2: 380 hardware 3D orbital particles & terminal nodes
        gl.enable(gl.BLEND)
        if (sceneState.light >= 0.5) {
          gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA)
        } else {
          gl.blendFunc(gl.SRC_ALPHA, gl.ONE)
        }
        activateProgram(gl, partProg)

        gl.bindBuffer(gl.ARRAY_BUFFER, seedBuf)
        gl.enableVertexAttribArray(partLoc.aSeed)
        gl.vertexAttribPointer(partLoc.aSeed, 3, gl.FLOAT, false, 0, 0)

        gl.bindBuffer(gl.ARRAY_BUFFER, kindBuf)
        gl.enableVertexAttribArray(partLoc.aKind)
        gl.vertexAttribPointer(partLoc.aKind, 1, gl.FLOAT, false, 0, 0)

        gl.uniform2f(partLoc.uRes, canvas.width, canvas.height)
        gl.uniform1f(partLoc.uTime, elapsed)
        gl.uniform2f(partLoc.uPtr, ptr.x, ptr.y)
        gl.uniform1f(partLoc.uCamYaw, sceneState.camYaw)
        gl.uniform1f(partLoc.uCamPitch, sceneState.camPitch)
        gl.uniform1f(partLoc.uCamDist, sceneState.camDist)
        gl.uniform2f(partLoc.uOffset, sceneState.offsetX, sceneState.offsetY)
        gl.uniform1f(partLoc.uExplode, sceneState.explode)
        gl.uniform1f(partLoc.uDim, sceneState.dim)
        gl.uniform1f(partLoc.uLight, sceneState.light)
        gl.drawArrays(gl.POINTS, 0, PARTICLE_COUNT)
      }

      rafId = window.requestAnimationFrame(render)
    }

    resize()
    setLive(true)
    rafId = window.requestAnimationFrame(render)

    window.addEventListener("pointermove", onPointerMove, { passive: true })
    window.addEventListener("resize", resize, { passive: true })

    return () => {
      window.cancelAnimationFrame(rafId)
      window.removeEventListener("pointermove", onPointerMove)
      window.removeEventListener("resize", resize)
      gl.deleteBuffer(quadBuf)
      gl.deleteBuffer(seedBuf)
      gl.deleteBuffer(kindBuf)
      gl.deleteProgram(monoProg)
      gl.deleteProgram(partProg)
    }
  }, [])

  function togglePause() {
    pausedRef.current = !pausedRef.current
    setPaused(pausedRef.current)
  }

  return (
    <div className="pointer-events-none fixed inset-0 z-0 overflow-clip bg-stage" aria-hidden="true">
      <img
        src="/ironside-visuals/hero-3d-poster.svg"
        alt=""
        className="iron-stage__poster--dark absolute inset-0 size-full object-cover opacity-55"
        width={640}
        height={280}
        fetchPriority="high"
      />
      <img
        src="/ironside-visuals/hero-3d-poster-light.svg"
        alt=""
        className="iron-stage__poster--light absolute inset-0 size-full object-cover opacity-80"
        width={640}
        height={280}
        fetchPriority="high"
      />
      <canvas
        ref={canvasRef}
        className={cn("iron-stage__canvas absolute inset-0 block size-full", live && "is-ready")}
      />
      {live ? (
        <div className="pointer-events-auto fixed end-5 inset-be-5 z-30">
          <Button
            type="button"
            variant="outline"
            size="icon-sm"
            className="rounded-full bg-background/85 backdrop-blur-sm"
            onClick={togglePause}
            aria-pressed={paused}
            aria-label={paused ? t("scene.resumeWebgl") : t("scene.pauseWebgl")}
          >
            {paused ? <PlayIcon weight="fill" aria-hidden="true" /> : <PauseIcon weight="fill" aria-hidden="true" />}
          </Button>
        </div>
      ) : null}
    </div>
  )
}
