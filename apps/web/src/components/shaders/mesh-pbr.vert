attribute vec3 aPos;
attribute vec3 aNrm;
attribute float aMat;

uniform mat4 uModel;
uniform mat4 uViewProj;
uniform mat3 uNormalMat;

varying vec3 vWorldPos;
varying vec3 vNormal;
varying float vMat;

void main() {
  vec4 wp = uModel * vec4(aPos, 1.0);
  vWorldPos = wp.xyz;
  vNormal = normalize(uNormalMat * aNrm);
  vMat = aMat;
  gl_Position = uViewProj * wp;
}
