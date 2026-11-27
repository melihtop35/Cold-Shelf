import * as THREE from "three";
import type { BoxArtDesign } from "../../types/ipc";

export interface PhysicalModelTextures {
  front: THREE.CanvasTexture;
  back: THREE.CanvasTexture;
  spine: THREE.CanvasTexture;
  disc: THREE.CanvasTexture;
  tray: THREE.CanvasTexture;
  stickerSheet: THREE.CanvasTexture;
}

export interface PhysicalModelState {
  isOpen: boolean;
  discPopped: boolean;
  isFlipped: boolean;
  foldProgress: number; // 0..1
  appliedStickers: boolean;
}

export interface PhysicalModelHandle {
  group: THREE.Group;
  updateAnimation: (dt: number, state: PhysicalModelState) => void;
  dispose: () => void;
}

const MM_SCALE = 0.02;

function createPaperMaterial(
  texture: THREE.CanvasTexture,
  finishStyle: string,
): THREE.MeshPhysicalMaterial {
  switch (finishStyle) {
    case "matte":
      return new THREE.MeshPhysicalMaterial({
        map: texture,
        roughness: 0.84,
        metalness: 0.0,
        clearcoat: 0.0,
      });
    case "metallic":
      return new THREE.MeshPhysicalMaterial({
        map: texture,
        roughness: 0.28,
        metalness: 0.62,
        clearcoat: 0.55,
        clearcoatRoughness: 0.18,
      });
    case "holographic":
      return new THREE.MeshPhysicalMaterial({
        map: texture,
        roughness: 0.18,
        metalness: 0.32,
        clearcoat: 1.0,
        clearcoatRoughness: 0.08,
        iridescence: 1.0,
        iridescenceIOR: 1.45,
        iridescenceThicknessRange: [150, 520],
      });
    default:
      return new THREE.MeshPhysicalMaterial({
        map: texture,
        roughness: 0.24,
        metalness: 0.04,
        clearcoat: 0.85,
        clearcoatRoughness: 0.12,
      });
  }
}

function buildOpticalDiscMesh(
  discTexture: THREE.CanvasTexture,
  radiusMm = 58,
): THREE.Group {
  const discGroup = new THREE.Group();
  const outerR = radiusMm * MM_SCALE;
  const innerR = 7.5 * MM_SCALE;
  const thick = 1.2 * MM_SCALE;

  // Printed top label ring
  const topGeo = new THREE.RingGeometry(innerR * 1.45, outerR, 64);
  const topMat = new THREE.MeshPhysicalMaterial({
    map: discTexture,
    roughness: 0.22,
    metalness: 0.35,
    clearcoat: 0.9,
    side: THREE.DoubleSide,
  });
  const topMesh = new THREE.Mesh(topGeo, topMat);
  topMesh.position.z = thick * 0.5 + 0.002;
  discGroup.add(topMesh);

  // Iridescent reflective data underside
  const botGeo = new THREE.RingGeometry(innerR * 1.45, outerR, 64);
  const botMat = new THREE.MeshPhysicalMaterial({
    color: 0xdbeafe,
    roughness: 0.08,
    metalness: 0.92,
    iridescence: 1.0,
    iridescenceIOR: 1.6,
    iridescenceThicknessRange: [200, 620],
    side: THREE.DoubleSide,
  });
  const botMesh = new THREE.Mesh(botGeo, botMat);
  botMesh.rotation.y = Math.PI;
  botMesh.position.z = -thick * 0.5 - 0.002;
  discGroup.add(botMesh);

  // Clear polycarbonate center hub ring
  const hubGeo = new THREE.RingGeometry(innerR, innerR * 1.45, 48);
  const hubMat = new THREE.MeshPhysicalMaterial({
    color: 0xe2e8f0,
    transparent: true,
    opacity: 0.55,
    roughness: 0.1,
    clearcoat: 1.0,
    side: THREE.DoubleSide,
  });
  const hubMesh = new THREE.Mesh(hubGeo, hubMat);
  discGroup.add(hubMesh);

  // Outer rim cylinder
  const rimGeo = new THREE.CylinderGeometry(outerR, outerR, thick, 64, 1, true);
  rimGeo.rotateX(Math.PI * 0.5);
  const rimMat = new THREE.MeshStandardMaterial({
    color: 0xcbd5e1,
    roughness: 0.25,
    metalness: 0.6,
  });
  discGroup.add(new THREE.Mesh(rimGeo, rimMat));

  return discGroup;
}

function buildUsbFlashProp(labelTex?: THREE.CanvasTexture): THREE.Group {
  const g = new THREE.Group();
  const bodyGeo = new THREE.BoxGeometry(16 * MM_SCALE, 44 * MM_SCALE, 7 * MM_SCALE);
  const bodyMat = new THREE.MeshStandardMaterial({
    color: 0x181b22,
    roughness: 0.45,
    metalness: 0.2,
  });
  const body = new THREE.Mesh(bodyGeo, bodyMat);
  g.add(body);

  const metalGeo = new THREE.BoxGeometry(12 * MM_SCALE, 12 * MM_SCALE, 4.5 * MM_SCALE);
  const metalMat = new THREE.MeshStandardMaterial({
    color: 0xd1d5db,
    roughness: 0.22,
    metalness: 0.88,
  });
  const connector = new THREE.Mesh(metalGeo, metalMat);
  connector.position.y = 28 * MM_SCALE;
  g.add(connector);

  if (labelTex) {
    const lblGeo = new THREE.PlaneGeometry(14 * MM_SCALE, 34 * MM_SCALE);
    const lblMat = createPaperMaterial(labelTex, "glossy");
    const lbl = new THREE.Mesh(lblGeo, lblMat);
    lbl.position.z = 3.55 * MM_SCALE;
    g.add(lbl);
  }
  return g;
}

function buildMicroSdProp(labelTex?: THREE.CanvasTexture): THREE.Group {
  const g = new THREE.Group();
  const cardGeo = new THREE.BoxGeometry(13 * MM_SCALE, 16 * MM_SCALE, 1.4 * MM_SCALE);
  const cardMat = new THREE.MeshStandardMaterial({
    color: 0x111318,
    roughness: 0.5,
    metalness: 0.15,
  });
  g.add(new THREE.Mesh(cardGeo, cardMat));

  const stripeGeo = new THREE.BoxGeometry(11 * MM_SCALE, 3.2 * MM_SCALE, 1.5 * MM_SCALE);
  const stripeMat = new THREE.MeshStandardMaterial({
    color: 0xf59e0b,
    roughness: 0.3,
    metalness: 0.5,
  });
  const stripe = new THREE.Mesh(stripeGeo, stripeMat);
  stripe.position.y = -4.5 * MM_SCALE;
  g.add(stripe);

  if (labelTex) {
    const lblGeo = new THREE.PlaneGeometry(11 * MM_SCALE, 10 * MM_SCALE);
    const lbl = new THREE.Mesh(lblGeo, createPaperMaterial(labelTex, "glossy"));
    lbl.position.set(0, 1.5 * MM_SCALE, 0.78 * MM_SCALE);
    g.add(lbl);
  }
  return g;
}

function createRoundedCardShape(w: number, h: number, r: number): THREE.Shape {
  const shape = new THREE.Shape();
  const hw = w * 0.5;
  const hh = h * 0.5;
  shape.moveTo(-hw + r, -hh);
  shape.lineTo(hw - r, -hh);
  shape.quadraticCurveTo(hw, -hh, hw, -hh + r);
  shape.lineTo(hw, hh - r);
  shape.quadraticCurveTo(hw, hh, hw - r, hh);
  shape.lineTo(-hw + r, hh);
  shape.quadraticCurveTo(-hw, hh, -hw, hh - r);
  shape.lineTo(-hw, -hh + r);
  shape.quadraticCurveTo(-hw, -hh, -hw + r, -hh);
  return shape;
}

function buildBlurayOrDvdCase(
  isBluray: boolean,
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  const root = new THREE.Group();
  const wMm = 135;
  const hMm = isBluray ? 171 : 190;
  const dMm = 14;
  const w = wMm * MM_SCALE;
  const h = hMm * MM_SCALE;
  const d = dMm * MM_SCALE;
  const halfD = d * 0.5;

  const plasticColor = new THREE.Color(design.casePlasticColor || (isBluray ? "#0b3d91" : "#14161c"));
  const plasticMat = new THREE.MeshPhysicalMaterial({
    color: plasticColor,
    roughness: 0.25,
    metalness: 0.02,
    clearcoat: 0.65,
    clearcoatRoughness: 0.2,
    transparent: isBluray,
    opacity: isBluray ? 0.88 : 0.98,
  });

  // Back half anchored at center
  const backHalf = new THREE.Group();
  root.add(backHalf);

  const backWall = new THREE.Mesh(
    new THREE.BoxGeometry(w, h, halfD * 0.35),
    plasticMat,
  );
  backWall.position.z = -halfD + halfD * 0.175;
  backHalf.add(backWall);

  // Back outer artwork
  const backArt = new THREE.Mesh(
    new THREE.PlaneGeometry(w * 0.96, h * 0.94),
    createPaperMaterial(textures.back, design.finishStyle),
  );
  backArt.rotation.y = Math.PI;
  backArt.position.z = -halfD - 0.004;
  backHalf.add(backArt);

  // Outer spine wall + spine artwork
  const spineWall = new THREE.Mesh(
    new THREE.BoxGeometry(0.03, h, d),
    plasticMat,
  );
  spineWall.position.set(-w * 0.5, 0, 0);
  backHalf.add(spineWall);

  const spineArt = new THREE.Mesh(
    new THREE.PlaneGeometry(d * 0.92, h * 0.94),
    createPaperMaterial(textures.spine, design.finishStyle),
  );
  spineArt.rotation.y = -Math.PI * 0.5;
  spineArt.position.set(-w * 0.5 - 0.018, 0, 0);
  backHalf.add(spineArt);

  // Top & Bottom plastic rails
  const railGeo = new THREE.BoxGeometry(w, 0.05, halfD);
  const topRail = new THREE.Mesh(railGeo, plasticMat);
  topRail.position.set(0, h * 0.5 - 0.025, -halfD * 0.5);
  const botRail = new THREE.Mesh(railGeo, plasticMat);
  botRail.position.set(0, -h * 0.5 + 0.025, -halfD * 0.5);
  backHalf.add(topRail, botRail);

  // Raised disc hub rosette inside back tray
  const rosette = new THREE.Mesh(
    new THREE.CylinderGeometry(7.2 * MM_SCALE, 8 * MM_SCALE, 3 * MM_SCALE, 32),
    plasticMat,
  );
  rosette.rotation.x = Math.PI * 0.5;
  rosette.position.set(0.05, -0.05, -halfD + 0.055);
  backHalf.add(rosette);

  // Optical disc seated inside tray
  const discMesh = buildOpticalDiscMesh(textures.disc, 56);
  const discBaseZ = -halfD + 0.072;
  discMesh.position.set(0.05, -0.05, discBaseZ);
  backHalf.add(discMesh);

  // Blu-ray translucent top banner lip
  if (isBluray) {
    const lip = new THREE.Mesh(
      new THREE.BoxGeometry(w * 0.99, 10 * MM_SCALE, d * 1.02),
      plasticMat,
    );
    lip.position.set(0, h * 0.5 - 5 * MM_SCALE, 0);
    backHalf.add(lip);
  }

  // Hinged Front Lid pivoted on left spine edge (-w * 0.5, 0, 0)
  const frontPivot = new THREE.Group();
  frontPivot.position.set(-w * 0.5, 0, halfD * 0.25);
  root.add(frontPivot);

  const lidShell = new THREE.Mesh(
    new THREE.BoxGeometry(w, h, halfD * 0.35),
    plasticMat,
  );
  lidShell.position.set(w * 0.5, 0, halfD * 0.55);
  frontPivot.add(lidShell);

  const frontArt = new THREE.Mesh(
    new THREE.PlaneGeometry(w * 0.96, h * 0.94),
    createPaperMaterial(textures.front, design.finishStyle),
  );
  frontArt.position.set(w * 0.5, 0, halfD * 0.74);
  frontPivot.add(frontArt);

  // Clear protective sleeve film over front art
  const sleeveMat = new THREE.MeshPhysicalMaterial({
    color: 0xffffff,
    transparent: true,
    opacity: 0.08,
    roughness: 0.05,
    clearcoat: 1.0,
  });
  const sleeve = new THREE.Mesh(
    new THREE.PlaneGeometry(w * 0.98, h * 0.96),
    sleeveMat,
  );
  sleeve.position.set(w * 0.5, 0, halfD * 0.76);
  frontPivot.add(sleeve);

  // Interior clip tabs on inside of front lid
  for (const cy of [-h * 0.28, h * 0.28]) {
    const clip = new THREE.Mesh(
      new THREE.BoxGeometry(10 * MM_SCALE, 5 * MM_SCALE, 2 * MM_SCALE),
      plasticMat,
    );
    clip.position.set(w * 0.85, cy, halfD * 0.34);
    frontPivot.add(clip);
  }

  let curOpenAngle = 0;
  let curDiscZ = discBaseZ;
  let curDiscRot = 0;

  return {
    group: root,
    updateAnimation(dt, state) {
      const targetAngle = state.isOpen ? -1.85 : 0;
      curOpenAngle += (targetAngle - curOpenAngle) * Math.min(1, dt * 8);
      frontPivot.rotation.y = curOpenAngle;

      const targetZ = state.isOpen && state.discPopped ? halfD + 0.45 : discBaseZ;
      curDiscZ += (targetZ - curDiscZ) * Math.min(1, dt * 8);
      discMesh.position.z = curDiscZ;
      if (state.isOpen && state.discPopped) {
        curDiscRot += dt * 0.6;
        discMesh.rotation.z = curDiscRot;
      }
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildCdJewelCase(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  const root = new THREE.Group();
  const w = 142 * MM_SCALE;
  const h = 125 * MM_SCALE;
  const d = 10.4 * MM_SCALE;

  const acrylicMat = new THREE.MeshPhysicalMaterial({
    color: new THREE.Color(design.casePlasticColor || "#e2e8f0"),
    transparent: true,
    opacity: 0.28,
    roughness: 0.06,
    metalness: 0.05,
    clearcoat: 1.0,
    clearcoatRoughness: 0.04,
  });

  const trayPlasticMat = new THREE.MeshStandardMaterial({
    color: 0x161922,
    roughness: 0.52,
    metalness: 0.1,
  });

  // Back tray + clear outer frame
  const baseGroup = new THREE.Group();
  root.add(baseGroup);

  const clearBack = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.03), acrylicMat);
  clearBack.position.z = -d * 0.5;
  baseGroup.add(clearBack);

  // Back inlay (137x118mm)
  const backInlay = new THREE.Mesh(
    new THREE.PlaneGeometry(137 * MM_SCALE, 118 * MM_SCALE),
    createPaperMaterial(textures.back, design.finishStyle),
  );
  backInlay.rotation.y = Math.PI;
  backInlay.position.z = -d * 0.5 - 0.017;
  baseGroup.add(backInlay);

  // Dual side 6.5mm spine strips
  for (const [sx, rotY] of [
    [-w * 0.5 - 0.005, -Math.PI * 0.5],
    [w * 0.5 + 0.005, Math.PI * 0.5],
  ] as const) {
    const spine = new THREE.Mesh(
      new THREE.PlaneGeometry(d * 0.9, 118 * MM_SCALE),
      createPaperMaterial(textures.spine, design.finishStyle),
    );
    spine.rotation.y = rotY;
    spine.position.set(sx, 0, 0);
    baseGroup.add(spine);
  }

  // Interior disc tray well
  const innerTray = new THREE.Mesh(
    new THREE.BoxGeometry(w * 0.92, h * 0.94, d * 0.35),
    trayPlasticMat,
  );
  innerTray.position.z = -d * 0.22;
  baseGroup.add(innerTray);

  const discMesh = buildOpticalDiscMesh(textures.disc, 57);
  const discBaseZ = -d * 0.02;
  discMesh.position.set(0.08, 0, discBaseZ);
  baseGroup.add(discMesh);

  // Hinged clear acrylic front lid
  const frontPivot = new THREE.Group();
  frontPivot.position.set(-w * 0.5, 0, d * 0.15);
  root.add(frontPivot);

  const clearLid = new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.03), acrylicMat);
  clearLid.position.set(w * 0.5, 0, d * 0.35);
  frontPivot.add(clearLid);

  // Square 120x120mm booklet inside front lid
  const booklet = new THREE.Mesh(
    new THREE.PlaneGeometry(120 * MM_SCALE, 120 * MM_SCALE),
    createPaperMaterial(textures.front, design.finishStyle),
  );
  booklet.position.set(w * 0.53, 0, d * 0.33);
  frontPivot.add(booklet);

  let curOpenAngle = 0;
  let curDiscZ = discBaseZ;

  return {
    group: root,
    updateAnimation(dt, state) {
      const targetAngle = state.isOpen ? -1.85 : 0;
      curOpenAngle += (targetAngle - curOpenAngle) * Math.min(1, dt * 8);
      frontPivot.rotation.y = curOpenAngle;

      const targetZ = state.isOpen && state.discPopped ? d + 0.42 : discBaseZ;
      curDiscZ += (targetZ - curDiscZ) * Math.min(1, dt * 8);
      discMesh.position.z = curDiscZ;
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildGameCardModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  const root = new THREE.Group();
  const cardHolder = new THREE.Group();
  root.add(cardHolder);

  const w = 63 * MM_SCALE * 1.6;
  const h = 88 * MM_SCALE * 1.6;
  const r = 4 * MM_SCALE * 1.6;
  const shape = createRoundedCardShape(w, h, r);

  const coreGeo = new THREE.ExtrudeGeometry(shape, {
    depth: 1.3 * MM_SCALE * 1.6,
    bevelEnabled: true,
    bevelThickness: 0.25 * MM_SCALE,
    bevelSize: 0.25 * MM_SCALE,
    bevelSegments: 3,
  });
  coreGeo.center();

  const edgeMat = new THREE.MeshPhysicalMaterial({
    color: new THREE.Color(design.palette.accent || "#f59e0b"),
    roughness: 0.25,
    metalness: 0.72,
    clearcoat: 0.9,
  });
  const coreMesh = new THREE.Mesh(coreGeo, edgeMat);
  cardHolder.add(coreMesh);

  const cardW = w * 0.96;
  const cardH = h * 0.96;
  const zOff = 0.9 * MM_SCALE * 1.6;

  const frontFace = new THREE.Mesh(
    new THREE.PlaneGeometry(cardW, cardH),
    createPaperMaterial(textures.front, design.finishStyle),
  );
  frontFace.position.z = zOff;
  cardHolder.add(frontFace);

  const backFace = new THREE.Mesh(
    new THREE.PlaneGeometry(cardW, cardH),
    createPaperMaterial(textures.back, design.finishStyle),
  );
  backFace.rotation.y = Math.PI;
  backFace.position.z = -zOff;
  cardHolder.add(backFace);

  let curRotY = 0;
  return {
    group: root,
    updateAnimation(dt, state) {
      const targetRot = state.isFlipped ? Math.PI : 0;
      curRotY += (targetRot - curRotY) * Math.min(1, dt * 7);
      cardHolder.rotation.y = curRotY;
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildPapercraftInsertModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  const root = new THREE.Group();
  const leftW = 90 * MM_SCALE;
  const centerW = 60 * MM_SCALE;
  const rightW = 90 * MM_SCALE;
  const h = 150 * MM_SCALE;
  const thick = 0.8 * MM_SCALE;

  const cardStockMat = new THREE.MeshStandardMaterial({
    color: new THREE.Color(design.palette.surfaceAlt || "#181b22"),
    roughness: 0.82,
    metalness: 0.04,
  });

  // Center physical media holder tray
  const centerPanel = new THREE.Mesh(new THREE.BoxGeometry(centerW, h, thick), cardStockMat);
  root.add(centerPanel);

  const centerFace = new THREE.Mesh(
    new THREE.PlaneGeometry(centerW, h),
    createPaperMaterial(textures.tray, "matte"),
  );
  centerFace.position.z = thick * 0.5 + 0.002;
  root.add(centerFace);

  // Miniature 3D microSD & USB flash props mounted in the tray slots
  const microSd = buildMicroSdProp();
  microSd.position.set(0, 36 * MM_SCALE, thick * 0.5 + 2 * MM_SCALE);
  root.add(microSd);

  const usbProp = buildUsbFlashProp();
  usbProp.position.set(0, -18 * MM_SCALE, thick * 0.5 + 4 * MM_SCALE);
  root.add(usbProp);

  // Left Wing Pivot (Front Cover)
  const leftPivot = new THREE.Group();
  leftPivot.position.set(-centerW * 0.5, 0, 0);
  root.add(leftPivot);

  const leftBoard = new THREE.Mesh(new THREE.BoxGeometry(leftW, h, thick), cardStockMat);
  leftBoard.position.set(-leftW * 0.5, 0, 0);
  leftPivot.add(leftBoard);

  const leftOuterArt = new THREE.Mesh(
    new THREE.PlaneGeometry(leftW, h),
    createPaperMaterial(textures.front, design.finishStyle),
  );
  leftOuterArt.position.set(-leftW * 0.5, 0, thick * 0.5 + 0.002);
  leftPivot.add(leftOuterArt);

  // Right Wing Pivot (Back Panel)
  const rightPivot = new THREE.Group();
  rightPivot.position.set(centerW * 0.5, 0, 0);
  root.add(rightPivot);

  const rightBoard = new THREE.Mesh(new THREE.BoxGeometry(rightW, h, thick), cardStockMat);
  rightBoard.position.set(rightW * 0.5, 0, 0);
  rightPivot.add(rightBoard);

  const rightOuterArt = new THREE.Mesh(
    new THREE.PlaneGeometry(rightW, h),
    createPaperMaterial(textures.back, design.finishStyle),
  );
  rightOuterArt.position.set(rightW * 0.5, 0, thick * 0.5 + 0.002);
  rightPivot.add(rightOuterArt);

  let curFold = 0.35;
  return {
    group: root,
    updateAnimation(dt, state) {
      curFold += (state.foldProgress - curFold) * Math.min(1, dt * 8);
      // Fold inward toward viewer (+Z) up to ~95 deg
      leftPivot.rotation.y = curFold * 1.55;
      rightPivot.rotation.y = -curFold * 1.55;
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildStickerSheetModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  const root = new THREE.Group();

  // Sheet Mode Group
  const sheetGroup = new THREE.Group();
  root.add(sheetGroup);

  const pageW = 210 * MM_SCALE * 0.85;
  const pageH = 297 * MM_SCALE * 0.85;
  const sheetMat = new THREE.MeshPhysicalMaterial({
    map: textures.stickerSheet,
    roughness: 0.35,
    clearcoat: 0.5,
  });
  const sheetBase = new THREE.Mesh(new THREE.BoxGeometry(pageW, pageH, 0.02), sheetMat);
  sheetGroup.add(sheetBase);

  // Raised vinyl die-cut relief decals over the 6 sticker zones
  const stickerMat = new THREE.MeshPhysicalMaterial({
    color: 0xffffff,
    transparent: true,
    opacity: 0.14,
    roughness: 0.08,
    clearcoat: 1.0,
  });
  const stickerZones = [
    [17, 24, 84, 38],
    [109, 24, 84, 38],
    [17, 70, 84, 38],
    [109, 70, 84, 38],
    [17, 116, 176, 68],
    [17, 192, 176, 68],
  ];
  for (const [lx, ly, lw, lh] of stickerZones) {
    const rw = (lw / 210) * pageW;
    const rh = (lh / 297) * pageH;
    const cx = ((lx + lw * 0.5) / 210 - 0.5) * pageW;
    const cy = (0.5 - (ly + lh * 0.5) / 297) * pageH;
    const decal = new THREE.Mesh(new THREE.BoxGeometry(rw, rh, 0.018), stickerMat);
    decal.position.set(cx, cy, 0.018);
    sheetGroup.add(decal);
  }

  // Applied on Physical Media Group (USB + microSD + Disc wearing stickers!)
  const appliedGroup = new THREE.Group();
  appliedGroup.visible = false;
  root.add(appliedGroup);

  const usb = buildUsbFlashProp(textures.spine);
  usb.scale.setScalar(2.4);
  usb.position.set(-1.3, 0, 0);
  appliedGroup.add(usb);

  const microSd = buildMicroSdProp(textures.front);
  microSd.scale.setScalar(3.4);
  microSd.position.set(0, -0.35, 0.25);
  appliedGroup.add(microSd);

  const disc = buildOpticalDiscMesh(textures.disc, 58);
  disc.scale.setScalar(0.85);
  disc.position.set(1.25, 0, 0);
  appliedGroup.add(disc);

  return {
    group: root,
    updateAnimation(dt, state) {
      sheetGroup.visible = !state.appliedStickers;
      appliedGroup.visible = state.appliedStickers;
      if (state.appliedStickers) {
        disc.rotation.z += dt * 0.25;
      }
      void design;
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function disposeGroup(group: THREE.Object3D) {
  group.traverse((obj) => {
    if (obj instanceof THREE.Mesh) {
      obj.geometry.dispose();
      if (Array.isArray(obj.material)) {
        for (const m of obj.material) m.dispose();
      } else {
        obj.material.dispose();
      }
    }
  });
}

export function buildPhysicalModelForDesign(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
): PhysicalModelHandle {
  switch (design.template) {
    case "bluray_case":
      return buildBlurayOrDvdCase(true, design, textures);
    case "dvd_case":
      return buildBlurayOrDvdCase(false, design, textures);
    case "cd_jewel":
      return buildCdJewelCase(design, textures);
    case "game_card":
      return buildGameCardModel(design, textures);
    case "papercraft_insert":
      return buildPapercraftInsertModel(design, textures);
    case "sticker_sheet":
      return buildStickerSheetModel(design, textures);
  }
}
