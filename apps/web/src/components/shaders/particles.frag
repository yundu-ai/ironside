precision mediump float;

varying float vAlpha;
varying float vKind;
uniform float uDim;
uniform float uLight;

void main() {
  vec2 p = gl_PointCoord - 0.5;
  float dist = length(p);
  if (dist > 0.5) discard;

  float core = 1.0 - dist * 2.0;
  vec3 darkCol = mix(vec3(0.76, 0.84, 0.94), vec3(1.0, 0.34, 0.16), step(0.82, vKind));
  vec3 lightCol = mix(vec3(0.32, 0.39, 0.49), vec3(0.88, 0.24, 0.07), step(0.82, vKind));
  vec3 col = mix(darkCol, lightCol, uLight);
  float alpha = pow(core, 1.6) * vAlpha * (1.0 - uDim * 0.65) * mix(1.0, 0.72, uLight);
  gl_FragColor = vec4(col, alpha);
}
