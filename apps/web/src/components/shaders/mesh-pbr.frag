precision highp float;

varying vec3 vWorldPos;
varying vec3 vNormal;
varying float vMat;

uniform vec3 uCamPos;
uniform float uTheme;

vec3 acesFilm(vec3 x) {
  float a = 2.51;
  float b = 0.03;
  float c = 2.43;
  float d = 0.59;
  float e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

vec3 studioEnv(vec3 dir) {
  float up = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
  vec3 base = mix(vec3(0.02, 0.024, 0.036), vec3(0.11, 0.145, 0.2), pow(up, 1.45));
  float keyBox = smoothstep(0.7, 0.95, dot(dir, normalize(vec3(0.48, 0.82, 0.42))));
  float fillBox = smoothstep(0.62, 0.94, dot(dir, normalize(vec3(-0.78, 0.34, 0.52))));
  float copperRim = smoothstep(0.65, 0.97, dot(dir, normalize(vec3(0.72, -0.22, -0.64))));
  base += vec3(2.15, 2.25, 2.45) * keyBox;
  base += vec3(0.45, 0.7, 1.15) * fillBox * 0.8;
  base += vec3(1.65, 0.44, 0.16) * copperRim * 0.92;
  return base;
}

void main() {
  vec3 nrm = normalize(vNormal);
  vec3 viewDir = normalize(uCamPos - vWorldPos);
  vec3 reflDir = reflect(-viewDir, nrm);
  vec3 env = studioEnv(reflDir);

  vec3 keyDir = normalize(vec3(0.55, 0.78, 0.52));
  vec3 fillDir = normalize(vec3(-0.72, 0.28, 0.45));
  float diffKey = max(dot(nrm, keyDir), 0.0);
  float diffFill = max(dot(nrm, fillDir), 0.0);
  float fres = pow(1.0 - max(dot(nrm, viewDir), 0.0), 3.6);
  vec3 hKey = normalize(keyDir + viewDir);
  float spec = pow(max(dot(nrm, hKey), 0.0), 56.0);

  vec3 col = vec3(0.0);

  if (uTheme < 0.5) {
    if (vMat < 1.5) {
      vec3 albedo = vec3(0.055, 0.064, 0.082);
      col = albedo * (0.28 + 0.95 * diffKey + 0.25 * diffFill);
      col += env * mix(0.26, 1.05, fres);
      col += vec3(1.2, 1.28, 1.4) * spec * 0.85;
      col += vec3(1.0, 0.32, 0.14) * pow(fres, 2.2) * 0.38;
    } else if (vMat < 2.5) {
      col = mix(vec3(0.14, 0.165, 0.21), env * vec3(0.92, 0.96, 1.02), 0.82) + vec3(1.25) * spec * 0.75;
    } else if (vMat < 3.5) {
      col = mix(vec3(0.28, 0.08, 0.03), env * vec3(1.2, 0.48, 0.24), 0.86) + vec3(1.4, 0.68, 0.4) * spec;
    } else {
      col = vec3(1.45, 0.38, 0.14) * (0.72 + 0.55 * diffKey) + env * fres * 0.5;
    }
  } else {
    if (vMat < 1.5) {
      vec3 suit = vec3(0.86, 0.89, 0.93);
      col = suit * (0.17 + 0.95 * diffKey + 0.28 * diffFill);
      col += env * fres * 0.3;
      col += vec3(1.0, 0.36, 0.16) * pow(fres, 2.5) * 0.32;
      col += vec3(0.95) * spec * 0.18;
    } else if (vMat < 2.5) {
      vec3 visorTint = vec3(1.12, 0.56, 0.28);
      col = env * visorTint * mix(0.68, 1.38, fres) + vec3(1.85, 1.28, 0.9) * spec * 1.15;
      col = mix(vec3(0.06, 0.03, 0.015), col, 0.94);
    } else if (vMat < 3.5) {
      vec3 metal = vec3(0.11, 0.135, 0.175);
      col = metal * (0.24 + 0.9 * diffKey + 0.22 * diffFill) + env * mix(0.22, 0.82, fres) + vec3(1.0) * spec * 0.7;
    } else {
      col = vec3(2.3, 0.55, 0.2);
    }
  }

  col = acesFilm(col * 1.06);
  col = pow(col, vec3(1.0 / 2.2));
  gl_FragColor = vec4(col, 1.0);
}
