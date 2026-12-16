precision mediump float;

varying float vTint;
varying float vAlpha;

void main() {
  vec2 p = gl_PointCoord - 0.5;
  float d = length(p);
  if (d > 0.5) discard;
  float glow = smoothstep(0.5, 0.06, d);
  vec3 col = mix(vec3(0.82, 0.9, 1.0), vec3(1.0, 0.44, 0.2), step(0.86, vTint));
  gl_FragColor = vec4(col, glow * vAlpha);
}
