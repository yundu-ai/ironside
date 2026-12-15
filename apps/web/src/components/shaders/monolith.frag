precision highp float;

varying vec2 vUv;
uniform vec2 uRes;
uniform float uTime;
uniform vec2 uPtr;
uniform float uCamYaw;
uniform float uCamPitch;
uniform float uCamDist;
uniform vec2 uOffset;
uniform float uExplode;
uniform float uFocusLayer;
uniform float uCellMorph;
uniform float uRingSpin;
uniform float uDim;
uniform float uPulse;
uniform float uLight;

mat2 rot2(float ang) {
  float c = cos(ang);
  float s = sin(ang);
  return mat2(c, -s, s, c);
}

float sdRoundBox(vec3 p, vec3 b, float r) {
  vec3 q = abs(p) - b;
  return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

float sdTorus(vec3 p, vec2 t) {
  vec2 q = vec2(length(p.xz) - t.x, p.y);
  return length(q) - t.y;
}

vec2 mapScene(vec3 p) {
  float bestD = 1e5;
  float bestId = 0.0;

  // Vertical spacing expands dramatically when GSAP ScrollTrigger scrubs uExplode (0 -> 1)
  float gap = mix(0.27, 0.54, uExplode);

  // 5 cold-steel titanium architectural layers (Reactivity -> Core -> Engine -> Backends -> UI)
  for (int i = 0; i < 5; i++) {
    float fi = float(i);
    float centered = fi - 2.0;
    float breathe = sin(uTime * 0.7 + fi * 0.85) * 0.022;
    float yOff = centered * gap + breathe;
    float radialFan = uExplode * sin(fi * 1.15 + 0.4) * 0.14;
    float w = 0.96 - fi * 0.085;

    vec3 q = p - vec3(radialFan, yOff, 0.0);
    float twist = uCamYaw * 0.25 + sin(uTime * 0.28 + fi * 0.35) * 0.14 + uPtr.x * 0.22 + fi * (0.04 + uExplode * 0.14);
    q.xz = rot2(twist) * q.xz;

    // Chamfered core slab
    float dSlab = sdRoundBox(q, vec3(w, 0.068, w * 0.74), 0.024);

    // Subtle milled technical groove on upper face
    float dCut = sdRoundBox(q - vec3(0.0, 0.064, 0.0), vec3(w * 0.68, 0.022, w * 0.46), 0.01);
    dSlab = max(dSlab, -dCut * 0.55);

    if (dSlab < bestD) {
      bestD = dSlab;
      bestId = fi + 1.0;
    }
  }

  // Two interlocking precision orbital titanium rings (Lusion sculptural depth)
  vec3 r1 = p;
  r1.xy = rot2(0.55 + uTime * 0.18 + uRingSpin) * r1.xy;
  r1.yz = rot2(0.42 + uPtr.y * 0.24) * r1.yz;
  float dRing1 = sdTorus(r1, vec2(1.42 + uExplode * 0.32, 0.018));
  if (dRing1 < bestD) {
    bestD = dRing1;
    bestId = 8.0;
  }

  vec3 r2 = p;
  r2.yz = rot2(-0.68 - uTime * 0.14 - uRingSpin * 0.7) * r2.yz;
  r2.xz = rot2(0.32 + uPtr.x * 0.22) * r2.xz;
  float dRing2 = sdTorus(r2, vec2(1.62 + uExplode * 0.24, 0.014));
  if (dRing2 < bestD) {
    bestD = dRing2;
    bestId = 9.0;
  }

  // Central reactive Signal energy conduit
  vec3 qc = p;
  float colHalfH = gap * 2.15 + 0.16;
  float dCol = max(length(qc.xz) - 0.038, abs(qc.y) - colHalfH);
  if (dCol < bestD) {
    bestD = dCol;
    bestId = 6.0;
  }

  // Perspective Terminal Cell floor plane
  float floorY = -gap * 2.55 - 0.55;
  float dFloor = p.y - floorY;
  if (dFloor < bestD) {
    bestD = dFloor;
    bestId = 7.0;
  }

  return vec2(bestD, bestId);
}

vec3 calcNorm(vec3 p) {
  vec2 e = vec2(0.0022, 0.0);
  return normalize(vec3(
    mapScene(p + e.xyy).x - mapScene(p - e.xyy).x,
    mapScene(p + e.yxy).x - mapScene(p - e.yxy).x,
    mapScene(p + e.yyx).x - mapScene(p - e.yyx).x
  ));
}

float calcAo(vec3 pos, vec3 nrm) {
  float occ = 0.0;
  float sca = 1.0;
  for (int j = 0; j < 4; j++) {
    float h = 0.04 + 0.11 * float(j);
    float d = mapScene(pos + h * nrm).x;
    occ += (h - d) * sca;
    sca *= 0.72;
  }
  return clamp(1.0 - 1.9 * occ, 0.18, 1.0);
}

void main() {
  vec2 uv = (gl_FragCoord.xy - 0.5 * uRes) / max(uRes.y, 1.0);
  uv -= uOffset;

  float yaw = uCamYaw + uPtr.x * 0.24;
  float pitch = clamp(uCamPitch + uPtr.y * 0.16, -0.35, 0.78);

  vec3 ro = vec3(
    sin(yaw) * cos(pitch) * uCamDist,
    sin(pitch) * uCamDist,
    cos(yaw) * cos(pitch) * uCamDist
  );
  vec3 ta = vec3(0.0, 0.0, 0.0);
  vec3 ww = normalize(ta - ro);
  vec3 uu = normalize(cross(ww, vec3(0.0, 1.0, 0.0)));
  vec3 vv = cross(uu, ww);
  vec3 rd = normalize(uv.x * uu + uv.y * vv + 1.65 * ww);

  // Studio atmosphere: obsidian dark vs architectural alabaster light
  float zenith = clamp(1.0 - length(uv * vec2(0.75, 1.15)), 0.0, 1.0);
  vec3 bgDark = mix(vec3(0.056, 0.062, 0.072), vec3(0.118, 0.136, 0.164), pow(zenith, 1.6));
  vec3 bgLight = mix(vec3(0.922, 0.934, 0.952), vec3(0.985, 0.989, 0.996), pow(zenith, 1.35));
  vec3 bgCol = mix(bgDark, bgLight, uLight);
  vec3 col = bgCol;

  vec3 accentOrange = mix(vec3(1.0, 0.29, 0.12), vec3(0.88, 0.24, 0.07), uLight);

  float t = 0.0;
  float matId = 0.0;
  for (int stepIdx = 0; stepIdx < 54; stepIdx++) {
    vec3 pos = ro + rd * t;
    vec2 h = mapScene(pos);
    if (h.x < 0.0018) {
      matId = h.y;
      break;
    }
    t += h.x * 0.9;
    if (t > 14.0) break;
  }

  if (matId > 0.5) {
    vec3 pos = ro + rd * t;
    vec3 nrm = calcNorm(pos);
    float ao = calcAo(pos, nrm);

    vec3 keyDir = normalize(vec3(0.58, 0.88, 0.62));
    vec3 rimDir = normalize(vec3(-0.78, 0.42, -0.58));
    float diffKey = max(dot(nrm, keyDir), 0.0);
    float diffRim = max(dot(nrm, rimDir), 0.0);
    vec3 hVec = normalize(keyDir - rd);
    float specSharp = pow(max(dot(nrm, hVec), 0.0), 54.0);
    float specBroad = pow(max(dot(nrm, hVec), 0.0), 14.0);
    float fres = pow(1.0 - max(dot(nrm, -rd), 0.0), 3.4);

    if (matId > 7.5) {
      // Precision brushed orbital rings
      vec3 ringDark = vec3(0.56, 0.64, 0.74) * (0.3 + 0.9 * diffKey) + vec3(0.92, 0.95, 1.0) * specSharp * 0.9;
      vec3 ringLight = vec3(0.42, 0.48, 0.56) * (0.55 + 0.65 * diffKey) + vec3(1.0) * specSharp * 0.75;
      float ringSpark = exp(-abs(sin(pos.x * 3.0 + uTime * 1.4)) * 9.0);
      col = mix(ringDark, ringLight, uLight) * ao + accentOrange * ringSpark * mix(0.35, 0.45, uLight) * uPulse;
    } else if (matId > 6.5) {
      // Perspective Terminal Cell grid floor
      vec2 cellUv = pos.xz * mix(2.4, 3.6, uCellMorph);
      vec2 grid = abs(fract(cellUv - 0.5) - 0.5) / 0.042;
      float lineMask = 1.0 - clamp(min(grid.x, grid.y), 0.0, 1.0);
      float distFade = exp(-length(pos.xz) * 0.34);

      vec3 floorDark = vec3(0.068, 0.076, 0.09);
      vec3 lineDark = mix(vec3(0.32, 0.38, 0.46), vec3(0.95, 0.36, 0.18), uCellMorph * 0.42);
      float underShadowDark = clamp(length(pos.xz) * 0.52, 0.18, 1.0);
      vec3 colDark = mix(floorDark, lineDark, lineMask * (0.42 + uCellMorph * 0.38) * distFade) * underShadowDark;
      colDark += vec3(0.16, 0.2, 0.26) * exp(-length(pos.xz) * 0.75) * 0.55;

      vec3 floorLight = vec3(0.945, 0.954, 0.968);
      vec3 lineLight = mix(vec3(0.68, 0.73, 0.8), vec3(0.88, 0.28, 0.1), uCellMorph * 0.48);
      float underShadowLight = mix(0.84, 1.0, clamp(length(pos.xz) * 0.55, 0.0, 1.0));
      vec3 colLight = mix(floorLight, lineLight, lineMask * (0.5 + uCellMorph * 0.35) * distFade) * underShadowLight;

      col = mix(colDark, colLight, uLight);
    } else if (matId > 5.5) {
      // Central Signal reactive energy core
      float waveY = mod(uTime * 0.85, 2.8) - 1.4;
      float energy = exp(-abs(pos.y - waveY) * 6.5);
      vec3 coreMetal = mix(vec3(0.36, 0.42, 0.5), vec3(0.45, 0.5, 0.58), uLight) * (0.45 + 0.55 * diffKey) + vec3(0.95, 0.97, 1.0) * specSharp * 0.6;
      col = coreMetal + accentOrange * (0.42 + energy * mix(1.35, 0.95, uLight)) * uPulse;
    } else {
      // Brushed titanium / satin aluminum slabs with optional Terminal-Cell scan morph
      float layerIdx = matId - 1.0;
      vec3 steelDarkA = vec3(0.16, 0.19, 0.23);
      vec3 steelDarkB = vec3(0.46, 0.53, 0.62);
      vec3 steelLightA = vec3(0.56, 0.61, 0.68);
      vec3 steelLightB = vec3(0.82, 0.86, 0.91);
      vec3 steelBase = mix(
        mix(steelDarkA, steelDarkB, layerIdx * 0.23),
        mix(steelLightA, steelLightB, layerIdx * 0.23),
        uLight
      );

      // Subtle anisotropic brushed texture
      float brush = sin(pos.x * 110.0 + pos.z * 28.0) * 0.018;
      float ambientTerm = mix(0.24, 0.56, uLight);
      float keyTerm = mix(0.92, 0.62, uLight);
      float rimTerm = mix(0.34, 0.24, uLight);
      col = (steelBase + brush) * (ambientTerm + keyTerm * diffKey + rimTerm * diffRim) * ao;
      col += vec3(0.92, 0.95, 1.0) * specSharp * mix(0.78, 0.65, uLight);
      col += vec3(0.66, 0.74, 0.84) * specBroad * mix(0.28, 0.18, uLight);
      col += mix(vec3(0.64, 0.74, 0.86), vec3(0.98, 0.99, 1.0), uLight) * fres * mix(0.52, 0.4, uLight);

      // Active layer highlight
      float edgeMask = clamp(1.0 - abs(nrm.y), 0.0, 1.0);
      float focusAmt = 0.0;
      if (uFocusLayer >= -0.2) {
        focusAmt = exp(-abs(layerIdx - uFocusLayer) * 3.4);
      } else {
        focusAmt = exp(-abs(layerIdx - mod(uTime * 0.75, 5.0)) * 2.3) * 0.65;
      }
      col = mix(
        col + accentOrange * (edgeMask * 0.75 + fres * 0.45) * focusAmt * uPulse,
        mix(col, accentOrange * 1.05, clamp((edgeMask * 0.65 + fres * 0.35) * focusAmt * uPulse, 0.0, 0.85)),
        uLight
      );

      // Terminal-Cell lattice morph overlay when scrolling into renderer chapter
      if (uCellMorph > 0.01) {
        vec2 cGrid = abs(fract(pos.xz * 7.5) - 0.5);
        float cLine = 1.0 - clamp(min(cGrid.x, cGrid.y) / 0.075, 0.0, 1.0);
        vec3 gridTintDark = col + vec3(0.58, 0.72, 0.86) * cLine * 0.55 + accentOrange * cLine * focusAmt * 0.5;
        vec3 gridTintLight = mix(col, mix(vec3(0.32, 0.4, 0.5), accentOrange, focusAmt), cLine * 0.55);
        col = mix(col, mix(gridTintDark, gridTintLight, uLight), uCellMorph);
      }
    }

    float fogAmt = 1.0 - exp(-t * t * 0.015);
    col = mix(col, bgCol, clamp(fogAmt, 0.0, 0.94));
  }

  // Smooth dim & vignette so foreground content stays 100% legible in both themes
  float vigStrength = mix(0.55, 0.94, uLight);
  float vig = clamp(1.0 - dot(uv * vec2(0.45, 0.68), uv * vec2(0.45, 0.68)), vigStrength, 1.0);
  col *= vig;
  vec3 dimTarget = mix(vec3(0.068, 0.072, 0.08), vec3(0.955, 0.96, 0.97), uLight);
  col = mix(col, dimTarget, clamp(uDim, 0.0, 0.84));

  // Micro-dither eliminates gradient banding
  float dither = (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
  col = pow(max(col + dither, 0.0), vec3(mix(0.93, 1.0, uLight)));
  gl_FragColor = vec4(col, 1.0);
}
