attribute vec3 aSeed;
attribute float aKind;

uniform vec2 uRes;
uniform float uTime;
uniform vec2 uPtr;
uniform float uCamYaw;
uniform float uCamPitch;
uniform float uCamDist;
uniform vec2 uOffset;
uniform float uExplode;

varying float vAlpha;
varying float vKind;

void main() {
  float orbitAng = aSeed.x + uTime * (0.09 + aSeed.z * 0.08);
  float radius = mix(1.35, 2.85, aSeed.y) + uExplode * 0.72;
  float elev = (aSeed.z - 0.5) * mix(2.2, 3.8, uExplode) + sin(uTime * 0.6 + aSeed.x * 3.0) * 0.12;

  vec3 pos = vec3(cos(orbitAng) * radius, elev, sin(orbitAng) * radius);

  float yaw = uCamYaw + uPtr.x * 0.24;
  float pitch = clamp(uCamPitch + uPtr.y * 0.16, -0.35, 0.78);

  vec3 ro = vec3(
    sin(yaw) * cos(pitch) * uCamDist,
    sin(pitch) * uCamDist,
    cos(yaw) * cos(pitch) * uCamDist
  );
  vec3 ww = normalize(-ro);
  vec3 uu = normalize(cross(ww, vec3(0.0, 1.0, 0.0)));
  vec3 vv = cross(uu, ww);

  vec3 rel = pos - ro;
  float zCam = dot(rel, ww);
  float xCam = dot(rel, uu);
  float yCam = dot(rel, vv);

  float aspect = uRes.x / max(uRes.y, 1.0);
  float focal = 1.65;
  vec2 ndc = vec2((xCam * focal) / max(zCam, 0.2) / aspect, (yCam * focal) / max(zCam, 0.2));
  ndc += uOffset * vec2(2.0 / aspect, 2.0);

  gl_Position = vec4(ndc, 0.0, 1.0);
  gl_PointSize = clamp((13.0 / max(zCam, 0.6)) * (0.65 + aKind * 0.65), 1.8, 5.5);

  vAlpha = clamp((1.0 - zCam * 0.12) * step(0.4, zCam), 0.0, 0.85);
  vKind = aKind;
}
