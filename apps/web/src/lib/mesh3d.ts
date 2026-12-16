export interface MeshGeometry {
  vertices: Float32Array // Interleaved VBO: px, py, pz, nx, ny, nz, matId (stride 7 floats)
  indices: Uint16Array
}

export class MeshBuilder {
  private verts: number[] = []
  private idx: number[] = []

  private pushVert(px: number, py: number, pz: number, nx: number, ny: number, nz: number, matId: number): number {
    const len = Math.hypot(nx, ny, nz) || 1
    const base = this.verts.length / 7
    this.verts.push(px, py, pz, nx / len, ny / len, nz / len, matId)
    return base
  }

  addEllipsoid(
    cx: number,
    cy: number,
    cz: number,
    rx: number,
    ry: number,
    rz: number,
    matId: number,
    segs = 28,
    rings = 18,
  ) {
    const start = this.verts.length / 7
    for (let y = 0; y <= rings; y++) {
      const v = (y / rings) * Math.PI
      const sv = Math.sin(v)
      const cv = Math.cos(v)
      for (let x = 0; x <= segs; x++) {
        const u = (x / segs) * Math.PI * 2
        const su = Math.sin(u)
        const cu = Math.cos(u)
        const px = cx + cu * sv * rx
        const py = cy + cv * ry
        const pz = cz + su * sv * rz
        this.pushVert(px, py, pz, (cu * sv) / rx, cv / ry, (su * sv) / rz, matId)
      }
    }
    const row = segs + 1
    for (let y = 0; y < rings; y++) {
      for (let x = 0; x < segs; x++) {
        const a = start + y * row + x
        const b = a + row
        this.idx.push(a, b, a + 1, b, b + 1, a + 1)
      }
    }
  }

  addCapsule(
    ax: number,
    ay: number,
    az: number,
    bx: number,
    by: number,
    bz: number,
    r: number,
    matId: number,
    segs = 20,
    hemiRings = 7,
  ) {
    const dx = bx - ax
    const dy = by - ay
    const dz = bz - az
    const axisLen = Math.hypot(dx, dy, dz) || 1
    const ux = dx / axisLen
    const uy = dy / axisLen
    const uz = dz / axisLen

    const refX = Math.abs(uy) < 0.9 ? 0 : 1
    const refY = Math.abs(uy) < 0.9 ? 1 : 0
    const refZ = 0
    let tx = uy * refZ - uz * refY
    let ty = uz * refX - ux * refZ
    let tz = ux * refY - uy * refX
    const tLen = Math.hypot(tx, ty, tz) || 1
    tx /= tLen
    ty /= tLen
    tz /= tLen
    const sx = uy * tz - uz * ty
    const sy = uz * tx - ux * tz
    const sz = ux * ty - uy * tx

    const totalRings = hemiRings * 2 + 1
    const start = this.verts.length / 7

    for (let ir = 0; ir <= totalRings; ir++) {
      const isTop = ir > hemiRings
      const theta = isTop
        ? ((ir - hemiRings - 1) / hemiRings) * (Math.PI * 0.5)
        : (ir / hemiRings - 1) * (Math.PI * 0.5)
      const cT = Math.cos(theta)
      const sT = Math.sin(theta)
      const baseX = isTop ? bx : ax
      const baseY = isTop ? by : ay
      const baseZ = isTop ? bz : az

      for (let is = 0; is <= segs; is++) {
        const phi = (is / segs) * Math.PI * 2
        const cP = Math.cos(phi)
        const sP = Math.sin(phi)
        const nx = (tx * cP + sx * sP) * cT + ux * sT
        const ny = (ty * cP + sy * sP) * cT + uy * sT
        const nz = (tz * cP + sz * sP) * cT + uz * sT
        this.pushVert(baseX + nx * r, baseY + ny * r, baseZ + nz * r, nx, ny, nz, matId)
      }
    }

    const row = segs + 1
    for (let ir = 0; ir < totalRings; ir++) {
      for (let is = 0; is < segs; is++) {
        const p0 = start + ir * row + is
        const p1 = p0 + row
        this.idx.push(p0, p1, p0 + 1, p1, p1 + 1, p0 + 1)
      }
    }
  }

  addTorus(
    cx: number,
    cy: number,
    cz: number,
    majorR: number,
    minorR: number,
    rotX: number,
    rotY: number,
    rotZ: number,
    matId: number,
    radialSegs = 16,
    tubularSegs = 48,
  ) {
    const cxR = Math.cos(rotX),
      sxR = Math.sin(rotX)
    const cyR = Math.cos(rotY),
      syR = Math.sin(rotY)
    const czR = Math.cos(rotZ),
      szR = Math.sin(rotZ)

    function rotateVec(x: number, y: number, z: number): [number, number, number] {
      const y1 = y * cxR - z * sxR
      const z1 = y * sxR + z * cxR
      const x2 = x * cyR + z1 * syR
      const z2 = -x * syR + z1 * cyR
      const x3 = x2 * czR - y1 * szR
      const y3 = x2 * szR + y1 * czR
      return [x3, y3, z2]
    }

    const start = this.verts.length / 7
    for (let j = 0; j <= radialSegs; j++) {
      const v = (j / radialSegs) * Math.PI * 2
      const cv = Math.cos(v)
      const sv = Math.sin(v)
      for (let i = 0; i <= tubularSegs; i++) {
        const u = (i / tubularSegs) * Math.PI * 2
        const cu = Math.cos(u)
        const su = Math.sin(u)
        const lx = (majorR + minorR * cv) * cu
        const ly = minorR * sv
        const lz = (majorR + minorR * cv) * su
        const lnx = cv * cu
        const lny = sv
        const lnz = cv * su
        const [rx, ry, rz] = rotateVec(lx, ly, lz)
        const [rnx, rny, rnz] = rotateVec(lnx, lny, lnz)
        this.pushVert(cx + rx, cy + ry, cz + rz, rnx, rny, rnz, matId)
      }
    }

    const row = tubularSegs + 1
    for (let j = 0; j < radialSegs; j++) {
      for (let i = 0; i < tubularSegs; i++) {
        const a = start + j * row + i
        const b = a + row
        this.idx.push(a, b, a + 1, b, b + 1, a + 1)
      }
    }
  }

  addSuperBox(
    cx: number,
    cy: number,
    cz: number,
    rx: number,
    ry: number,
    rz: number,
    roundness: number,
    matId: number,
    segs = 24,
    rings = 16,
  ) {
    const start = this.verts.length / 7
    const e = roundness // Superellipsoid exponent: approaches box as e -> 0+, sphere at e = 1.
    function spow(v: number, p: number) {
      return Math.sign(v) * Math.pow(Math.abs(v), p)
    }

    for (let iy = 0; iy <= rings; iy++) {
      const v = (iy / rings - 0.5) * Math.PI
      const cv = Math.cos(v)
      const sv = Math.sin(v)
      for (let ix = 0; ix <= segs; ix++) {
        const u = (ix / segs - 0.5) * Math.PI * 2
        const cu = Math.cos(u)
        const su = Math.sin(u)
        const px = cx + rx * spow(cv, e) * spow(cu, e)
        const py = cy + ry * spow(sv, e)
        const pz = cz + rz * spow(cv, e) * spow(su, e)
        const nx = (spow(cv, 2 - e) * spow(cu, 2 - e)) / rx
        const ny = spow(sv, 2 - e) / ry
        const nz = (spow(cv, 2 - e) * spow(su, 2 - e)) / rz
        this.pushVert(px, py, pz, nx, ny, nz, matId)
      }
    }

    const row = segs + 1
    for (let iy = 0; iy < rings; iy++) {
      for (let ix = 0; ix < segs; ix++) {
        const a = start + iy * row + ix
        const b = a + row
        this.idx.push(a, a + 1, b, b, a + 1, b + 1)
      }
    }
  }

  build(): MeshGeometry {
    return {
      vertices: new Float32Array(this.verts),
      indices: new Uint16Array(this.idx),
    }
  }
}

export function buildHeroSculptureMesh(): MeshGeometry {
  const b = new MeshBuilder()
  b.addEllipsoid(0, 0, 0, 0.38, 0.38, 0.38, 4, 28, 18)

  for (let i = 0; i < 6; i++) {
    const ang = (i / 6) * Math.PI * 2
    const cx = Math.cos(ang) * 0.64
    const cy = Math.sin(ang * 2) * 0.34
    const cz = Math.sin(ang) * 0.64
    if (i % 2 === 0) {
      b.addCapsule(cx - 0.18, cy - 0.12, cz, cx + 0.18, cy + 0.12, cz, 0.25, 1, 22, 8)
    } else {
      b.addSuperBox(cx, cy, cz, 0.3, 0.3, 0.3, 0.42, 1, 24, 16)
    }
  }

  b.addTorus(0, 0, 0, 1.38, 0.044, 0.68, 0.25, 0.42, 2, 18, 64)
  b.addTorus(0, 0, 0, 1.58, 0.026, -0.76, -0.35, 0.2, 3, 16, 64)
  return b.build()
}

export function buildAstronautMesh(): MeshGeometry {
  const b = new MeshBuilder()

  b.addEllipsoid(0, 0.68, 0.02, 0.315, 0.32, 0.315, 1, 32, 22)
  b.addTorus(0, 0.39, 0.01, 0.215, 0.045, 0, 0, 0, 3, 16, 36)
  b.addSuperBox(-0.31, 0.68, 0.02, 0.04, 0.075, 0.075, 0.45, 3, 14, 10)
  b.addSuperBox(0.31, 0.68, 0.02, 0.04, 0.075, 0.075, 0.45, 3, 14, 10)

  b.addEllipsoid(0, 0.69, 0.115, 0.248, 0.215, 0.242, 2, 32, 20)
  b.addTorus(0, 0.69, 0.155, 0.236, 0.02, Math.PI * 0.5, 0, 0, 3, 16, 42)

  b.addSuperBox(0, 0.05, 0, 0.36, 0.4, 0.25, 0.55, 1, 28, 18)
  b.addSuperBox(0, -0.34, 0, 0.3, 0.18, 0.22, 0.58, 1, 24, 14)

  b.addCapsule(-0.35, 0.24, 0.02, -0.6, 0.03, 0.2, 0.12, 1, 20, 7)
  b.addCapsule(-0.6, 0.03, 0.2, -0.54, -0.17, 0.44, 0.1, 1, 20, 7)
  b.addEllipsoid(-0.54, -0.18, 0.47, 0.105, 0.1, 0.12, 3, 18, 12)

  b.addCapsule(0.35, 0.24, 0.02, 0.64, 0.15, 0.15, 0.12, 1, 20, 7)
  b.addCapsule(0.64, 0.15, 0.15, 0.75, 0.42, 0.32, 0.1, 1, 20, 7)
  b.addEllipsoid(0.76, 0.44, 0.34, 0.105, 0.1, 0.12, 3, 18, 12)

  b.addCapsule(-0.16, -0.42, 0.0, -0.25, -0.84, 0.24, 0.135, 1, 20, 7)
  b.addCapsule(-0.25, -0.84, 0.24, -0.21, -1.23, 0.06, 0.11, 1, 20, 7)
  b.addSuperBox(-0.21, -1.29, 0.13, 0.125, 0.095, 0.19, 0.42, 3, 16, 12)

  b.addCapsule(0.16, -0.42, 0.0, 0.23, -0.9, -0.05, 0.135, 1, 20, 7)
  b.addCapsule(0.23, -0.9, -0.05, 0.3, -1.32, -0.24, 0.11, 1, 20, 7)
  b.addSuperBox(0.3, -1.38, -0.17, 0.125, 0.095, 0.19, 0.42, 3, 16, 12)

  b.addSuperBox(0, 0.14, -0.32, 0.29, 0.37, 0.16, 0.38, 3, 22, 14)
  b.addSuperBox(0, 0.1, 0.25, 0.18, 0.13, 0.07, 0.36, 3, 18, 12)
  b.addSuperBox(0, -0.24, 0, 0.33, 0.055, 0.25, 0.35, 3, 20, 10)
  b.addSuperBox(0, 0.11, 0.325, 0.075, 0.025, 0.018, 0.35, 4, 12, 8)

  return b.build()
}
