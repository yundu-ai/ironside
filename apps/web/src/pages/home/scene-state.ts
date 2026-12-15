export interface SceneUniforms {
  camYaw: number
  camPitch: number
  camDist: number
  offsetX: number
  offsetY: number
  explode: number
  focusLayer: number
  cellMorph: number
  ringSpin: number
  dim: number
  pulse: number
  light: number
}

// Mutable WebGL uniform bridge animated directly by GSAP timelines & ScrollTrigger
// without triggering React re-renders.
export const sceneState: SceneUniforms = {
  camYaw: 0.52,
  camPitch: 0.26,
  camDist: 5.6,
  offsetX: 0.0,
  offsetY: 0.04,
  explode: 0.42,
  focusLayer: -1.0,
  cellMorph: 0.0,
  ringSpin: 0.0,
  dim: 0.0,
  pulse: 1.0,
  light: 0.0,
}

export function resetSceneState() {
  sceneState.camYaw = 0.52
  sceneState.camPitch = 0.26
  sceneState.camDist = 3.75
  sceneState.offsetX = 0.0
  sceneState.offsetY = 0.04
  sceneState.explode = 0.08
  sceneState.focusLayer = -1.0
  sceneState.cellMorph = 0.0
  sceneState.ringSpin = 0.0
  sceneState.dim = 0.0
  sceneState.pulse = 1.0
}
