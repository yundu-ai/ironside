attribute vec3 aStarPos;
attribute float aStarSize;
attribute float aStarTint;

uniform mat4 uViewProj;
uniform float uTime;
uniform float uScroll;

varying float vTint;
varying float vAlpha;

void main() {
  vec3 pos = aStarPos;
  pos.y = mod(pos.y + uScroll * 3.5 + uTime * 0.05 + 8.0, 16.0) - 8.0;
  vec4 clip = uViewProj * vec4(pos, 1.0);
  gl_Position = clip;
  gl_PointSize = clamp(aStarSize * (7.5 / max(clip.w, 1.0)), 1.5, 4.5);
  vTint = aStarTint;
  vAlpha = 0.55 + 0.45 * sin(uTime * 1.8 + aStarPos.x * 9.0 + aStarPos.z * 7.0);
}
