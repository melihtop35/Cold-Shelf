import * as THREE from "three";
import { PHYSICAL_SPECS, type BoxArtDesign, type PrintableCase } from "../../types/ipc";
import { papercraftLayout } from "./papercraftLayout";

export interface PhysicalModelTextures {
  front: THREE.CanvasTexture;
  back: THREE.CanvasTexture;
  spine: THREE.CanvasTexture;
  disc: THREE.CanvasTexture;
  tray: THREE.CanvasTexture;
  stickerSheet: THREE.CanvasTexture;
}

export interface PhysicalModelState {
  openAngleDeg: number; // 0..180 for printable cases
  discPopped: boolean;
  isFlipped: boolean;
  foldProgress: number; // 0..1
  appliedStickers: boolean;
}

export interface PhysicalModelHandle {
  group: THREE.Group;
  updateAnimation: (dt: number, state: PhysicalModelState) => boolean;
  updateTextures: (textures: PhysicalModelTextures) => void;
  dispose: () => void;
}

const MM_SCALE = 0.02;

function stepDamp(cur: number, target: number, dt: number, speed: number): [number, boolean] {
  const diff = target - cur;
  if (Math.abs(diff) < 0.0005) {
    return [target, cur !== target];
  }
  const next = cur + diff * Math.min(1, dt * speed);
  if (Math.abs(target - next) < 0.0005) {
    return [target, true];
  }
  return [next, true];
}

function swapMaterialTexture(
  mat: THREE.MeshPhysicalMaterial | THREE.MeshStandardMaterial | undefined,
  tex: THREE.CanvasTexture,
) {
  if (mat && mat.map !== tex) {
    mat.map = tex;
    mat.needsUpdate = true;
  }
}

function smoothstep(edge0: number, edge1: number, x: number): number {
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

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
  radiusMm = PHYSICAL_SPECS.mediaHolder.discDiameterMm * 0.5,
): { group: THREE.Group; topMaterial: THREE.MeshPhysicalMaterial } {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const discGroup = new THREE.Group();
  discGroup.name = "optical-disc";
  const outerR = radiusMm * MM_SCALE;
  const innerR = mh.discHoleDiameterMm * 0.5 * MM_SCALE;
  const thick = mh.discThicknessMm * MM_SCALE;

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
  discGroup.add(new THREE.Mesh(hubGeo, hubMat));

  // Outer rim cylinder
  const rimGeo = new THREE.CylinderGeometry(outerR, outerR, thick, 64, 1, true);
  rimGeo.rotateX(Math.PI * 0.5);
  const rimMat = new THREE.MeshStandardMaterial({
    color: 0xcbd5e1,
    roughness: 0.25,
    metalness: 0.6,
  });
  discGroup.add(new THREE.Mesh(rimGeo, rimMat));

  return { group: discGroup, topMaterial: topMat };
}

function buildUsbFlashProp(
  design?: BoxArtDesign,
  labelTex?: THREE.CanvasTexture,
  onLabelMat?: (mat: THREE.MeshPhysicalMaterial) => void,
): THREE.Group {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const usb = design?.usbCradle;
  const bw = (usb?.bodyWidthMm ?? mh.usbDefaultWidthMm) * MM_SCALE;
  const bt = (usb?.bodyThicknessMm ?? mh.usbDefaultThicknessMm) * MM_SCALE;
  const bl = (usb?.bodyLengthMm ?? mh.usbDefaultLengthMm) * MM_SCALE;
  const isUsbC = usb?.connector === "usb_c";

  const connW = (isUsbC ? mh.usbCSocketWMm - 0.5 : mh.usbASocketWMm - 0.5) * MM_SCALE;
  const connT = (isUsbC ? mh.usbCSocketTMm - 0.5 : mh.usbASocketTMm - 0.5) * MM_SCALE;
  const connL = (isUsbC ? mh.usbCSocketDMm : mh.usbASocketDMm) * MM_SCALE;

  const g = new THREE.Group();
  const bodyMat = new THREE.MeshStandardMaterial({
    color: 0x181b22,
    roughness: 0.42,
    metalness: 0.28,
  });
  const body = new THREE.Mesh(new THREE.BoxGeometry(bw, bl, bt), bodyMat);
  body.position.y = -connL * 0.5;
  g.add(body);

  const metalMat = new THREE.MeshStandardMaterial({
    color: 0xd1d5db,
    roughness: 0.2,
    metalness: 0.9,
  });
  const connector = new THREE.Mesh(new THREE.BoxGeometry(connW, connL, connT), metalMat);
  connector.position.y = bl * 0.5;
  g.add(connector);

  // Subtle amber LED / collar trim
  const trim = new THREE.Mesh(
    new THREE.BoxGeometry(bw * 1.01, 2 * MM_SCALE, bt * 1.01),
    new THREE.MeshStandardMaterial({ color: 0xf59e0b, roughness: 0.35, metalness: 0.4 }),
  );
  trim.position.y = bl * 0.5 - connL * 0.5 - 3 * MM_SCALE;
  g.add(trim);

  if (labelTex) {
    const lblMat = createPaperMaterial(labelTex, "glossy");
    onLabelMat?.(lblMat);
    const lbl = new THREE.Mesh(
      new THREE.PlaneGeometry(bw * 0.85, bl * 0.72),
      lblMat,
    );
    lbl.position.set(0, -connL * 0.5, bt * 0.5 + 0.004);
    g.add(lbl);
  }
  return g;
}

function buildMicroSdProp(
  labelTex?: THREE.CanvasTexture,
  onLabelMat?: (mat: THREE.MeshPhysicalMaterial) => void,
): THREE.Group {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const w = mh.microSdCardWMm * MM_SCALE;
  const h = mh.microSdCardHMm * MM_SCALE;
  const t = mh.microSdCardTMm * MM_SCALE;

  const g = new THREE.Group();
  g.add(
    new THREE.Mesh(
      new THREE.BoxGeometry(w, h, t),
      new THREE.MeshStandardMaterial({ color: 0x111318, roughness: 0.5, metalness: 0.15 }),
    ),
  );

  const stripe = new THREE.Mesh(
    new THREE.BoxGeometry(w * 0.86, 2.8 * MM_SCALE, t * 1.08),
    new THREE.MeshStandardMaterial({ color: 0xf59e0b, roughness: 0.3, metalness: 0.5 }),
  );
  stripe.position.y = -h * 0.3;
  g.add(stripe);

  if (labelTex) {
    const lblMat = createPaperMaterial(labelTex, "glossy");
    onLabelMat?.(lblMat);
    const lbl = new THREE.Mesh(
      new THREE.PlaneGeometry(w * 0.82, h * 0.58),
      lblMat,
    );
    lbl.position.set(0, h * 0.12, t * 0.5 + 0.002);
    g.add(lbl);
  }
  return g;
}

function buildFullSdProp(): THREE.Group {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const w = mh.fullSdCardWMm * MM_SCALE;
  const h = mh.fullSdCardHMm * MM_SCALE;
  const t = mh.fullSdCardTMm * MM_SCALE;
  const c = mh.fullSdChamferMm * MM_SCALE;

  const shape = new THREE.Shape();
  shape.moveTo(-w * 0.5, -h * 0.5);
  shape.lineTo(w * 0.5, -h * 0.5);
  shape.lineTo(w * 0.5, h * 0.5 - c);
  shape.lineTo(w * 0.5 - c, h * 0.5);
  shape.lineTo(-w * 0.5, h * 0.5);
  shape.closePath();

  const geo = new THREE.ExtrudeGeometry(shape, { depth: t, bevelEnabled: false });
  geo.center();

  const g = new THREE.Group();
  g.add(
    new THREE.Mesh(
      geo,
      new THREE.MeshStandardMaterial({ color: 0x161922, roughness: 0.42, metalness: 0.18 }),
    ),
  );

  // Label sticker face + write-protect slider
  const label = new THREE.Mesh(
    new THREE.PlaneGeometry(w * 0.8, h * 0.56),
    new THREE.MeshStandardMaterial({ color: 0x0f172a, roughness: 0.35 }),
  );
  label.position.set(0, -h * 0.06, t * 0.5 + 0.002);
  g.add(label);

  const stripe = new THREE.Mesh(
    new THREE.PlaneGeometry(w * 0.8, 3.2 * MM_SCALE),
    new THREE.MeshStandardMaterial({ color: 0xf59e0b, roughness: 0.3 }),
  );
  stripe.position.set(0, h * 0.16, t * 0.5 + 0.003);
  g.add(stripe);

  const lockTab = new THREE.Mesh(
    new THREE.BoxGeometry(2.2 * MM_SCALE, 5.2 * MM_SCALE, t * 1.06),
    new THREE.MeshStandardMaterial({ color: 0xe2e8f0, roughness: 0.35 }),
  );
  lockTab.position.set(-w * 0.48, h * 0.12, 0);
  g.add(lockTab);

  return g;
}

interface ModularTrayHandle {
  group: THREE.Group;
  updatePop: (dt: number, isOpen: boolean, popped: boolean) => boolean;
  updateDiscTexture: (discTex: THREE.CanvasTexture) => void;
}

function buildModularMediaTray3D(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  trayMat: THREE.Material,
  cavityW: number,
  cavityH: number,
  cavityBaseZ: number,
  maxCavityDepth: number,
  isCdJewel = false,
  initialState?: PhysicalModelState,
): ModularTrayHandle {
  const mh = PHYSICAL_SPECS.mediaHolder;
  const g = new THREE.Group();
  const mediaProps: THREE.Object3D[] = [];
  let discTopMat: THREE.MeshPhysicalMaterial | undefined;
  let mediaBaseZ = cavityBaseZ + 2 * MM_SCALE;

  if (design.mediaHolder === "optical_disc") {
    const wellR = Math.min(
      mh.discCavityDiameterMm * 0.5 * MM_SCALE,
      Math.min(cavityW, cavityH) * 0.499,
    );
    const wellDepth = 1.6 * MM_SCALE;
    const ringMat = new THREE.MeshStandardMaterial({
      color: 0x0d1017,
      roughness: 0.62,
      metalness: 0.1,
    });
    const ring = new THREE.Mesh(
      new THREE.RingGeometry(wellR, Math.max(wellR, Math.min(cavityW, cavityH) * 0.5), 48),
      ringMat,
    );
    ring.position.set(0.04, 0, cavityBaseZ + wellDepth * 0.5);
    g.add(ring);

    // 6-petal spring-flex 14.7mm rosette hub
    const hubR = mh.hubRosetteDiameterMm * 0.5 * MM_SCALE;
    const hubH = mh.hubHeightMm * MM_SCALE;
    for (let i = 0; i < 6; i++) {
      const ang = (i * Math.PI) / 3;
      const petal = new THREE.Mesh(
        new THREE.BoxGeometry(hubR * 0.55, hubR * 0.35, hubH),
        trayMat,
      );
      petal.position.set(
        0.04 + Math.cos(ang) * hubR * 0.58,
        Math.sin(ang) * hubR * 0.58,
        cavityBaseZ + hubH * 0.5,
      );
      petal.rotation.z = ang;
      g.add(petal);
    }

    const discRadius = isCdJewel
      ? PHYSICAL_SPECS.cdJewelLayout.discRadiusMm
      : mh.discDiameterMm * 0.5;
    const discBuilt = buildOpticalDiscMesh(textures.disc, discRadius);
    discTopMat = discBuilt.topMaterial;
    mediaBaseZ = cavityBaseZ + 2.4 * MM_SCALE;
    discBuilt.group.position.set(0.04, 0, mediaBaseZ);
    g.add(discBuilt.group);
    mediaProps.push(discBuilt.group);
  } else {
    // Solid molded insert bed filling cavity
    const deckH = Math.min(maxCavityDepth * 0.72, 4.2 * MM_SCALE);
    const insertW = cavityW * 0.86;
    const insertH = cavityH * 0.78;
    const insertDeck = new THREE.Mesh(
      new THREE.BoxGeometry(insertW, insertH, deckH),
      trayMat,
    );
    insertDeck.position.z = cavityBaseZ + deckH * 0.5;
    g.add(insertDeck);

    const pocketFloorMat = new THREE.MeshStandardMaterial({
      color: 0x090b10,
      roughness: 0.78,
      metalness: 0.08,
    });

    if (design.mediaHolder === "micro_sd") {
      const pw = mh.microSdPocketWMm * MM_SCALE;
      const ph = mh.microSdPocketHMm * MM_SCALE;
      const pd = mh.microSdPocketDMm * MM_SCALE;
      const dualOff = mh.microSdDualOffsetMm * MM_SCALE;
      const offsets = design.microSdBackupSlot ? [-dualOff, dualOff] : [0];
      mediaBaseZ = cavityBaseZ + deckH + 0.3 * MM_SCALE;

      for (const dx of offsets) {
        const pocketRim = new THREE.Mesh(
          new THREE.BoxGeometry(pw + 3.2 * MM_SCALE, ph + 3.2 * MM_SCALE, pd),
          trayMat,
        );
        pocketRim.position.set(dx, 0, cavityBaseZ + deckH + pd * 0.35);
        g.add(pocketRim);

        const pocketWell = new THREE.Mesh(
          new THREE.BoxGeometry(pw, ph, pd * 0.4),
          pocketFloorMat,
        );
        pocketWell.position.set(dx, 0, cavityBaseZ + deckH + pd * 0.72);
        g.add(pocketWell);

        const card = buildMicroSdProp();
        card.position.set(dx, 0, mediaBaseZ + pd * 0.65);
        g.add(card);
        mediaProps.push(card);
      }
    } else if (design.mediaHolder === "full_sd") {
      const pw = mh.fullSdPocketWMm * MM_SCALE;
      const ph = mh.fullSdPocketHMm * MM_SCALE;
      const pd = mh.fullSdPocketDMm * MM_SCALE;
      mediaBaseZ = cavityBaseZ + deckH + 0.5 * MM_SCALE;

      const rim = new THREE.Mesh(
        new THREE.BoxGeometry(pw + 4.4 * MM_SCALE, ph + 4.4 * MM_SCALE, pd),
        trayMat,
      );
      rim.position.set(0, 0, cavityBaseZ + deckH + pd * 0.35);
      g.add(rim);

      const well = new THREE.Mesh(
        new THREE.BoxGeometry(pw, ph, pd * 0.45),
        pocketFloorMat,
      );
      well.position.set(0, 0, cavityBaseZ + deckH + pd * 0.72);
      g.add(well);

      const sd = buildFullSdProp();
      sd.position.set(0, 0, mediaBaseZ + pd * 0.65);
      g.add(sd);
      mediaProps.push(sd);
    } else {
      // Modular USB dynamic cradle + compliant spring-grip ribs
      const usb = design.usbCradle;
      const bw = (usb.bodyWidthMm + mh.usbClearanceMm) * MM_SCALE;
      const bl = (usb.bodyLengthMm + mh.usbClearanceMm) * MM_SCALE;
      const bt = usb.bodyThicknessMm * MM_SCALE;
      const isUsbC = usb.connector === "usb_c";
      const sockW = (isUsbC ? mh.usbCSocketWMm : mh.usbASocketWMm) * MM_SCALE;
      const sockD = (isUsbC ? mh.usbCSocketDMm : mh.usbASocketDMm) * MM_SCALE;
      const wallT = 2.2 * MM_SCALE;
      const cradleH = Math.min(maxCavityDepth * 0.85, Math.max(3.5 * MM_SCALE, bt * 0.68));
      const totalL = bl + sockD;
      const bodyCenterY = -sockD * 0.5;
      const dockCenterY = totalL * 0.5 - sockD * 0.5;

      // Left & Right cradle walls + spring-grip ribs
      for (const side of [-1, 1] as const) {
        const wall = new THREE.Mesh(
          new THREE.BoxGeometry(wallT, bl + wallT, cradleH),
          trayMat,
        );
        wall.position.set(
          side * (bw * 0.5 + wallT * 0.5),
          bodyCenterY,
          cavityBaseZ + deckH + cradleH * 0.45,
        );
        g.add(wall);

        const rib = new THREE.Mesh(
          new THREE.BoxGeometry(0.6 * MM_SCALE, bl * 0.25, cradleH * 0.85),
          new THREE.MeshStandardMaterial({ color: 0xf59e0b, roughness: 0.4 }),
        );
        rib.position.set(
          side * (bw * 0.5 - 0.15 * MM_SCALE),
          bodyCenterY,
          cavityBaseZ + deckH + cradleH * 0.5,
        );
        g.add(rib);
      }

      // Connector dock collar
      const dockCollar = new THREE.Mesh(
        new THREE.BoxGeometry(sockW + wallT * 2, sockD + wallT, cradleH),
        trayMat,
      );
      dockCollar.position.set(0, dockCenterY, cavityBaseZ + deckH + cradleH * 0.45);
      g.add(dockCollar);

      const dockVoid = new THREE.Mesh(
        new THREE.BoxGeometry(sockW, sockD, cradleH * 0.35),
        pocketFloorMat,
      );
      dockVoid.position.set(0, dockCenterY, cavityBaseZ + deckH + cradleH * 0.82);
      g.add(dockVoid);

      mediaBaseZ = cavityBaseZ + deckH + bt * 0.5 + 0.3 * MM_SCALE;
      const usbProp = buildUsbFlashProp(design);
      usbProp.position.set(0, 0, mediaBaseZ);
      g.add(usbProp);
      mediaProps.push(usbProp);
    }
  }

  const initOpen = (initialState?.openAngleDeg ?? 0) > 15;
  let curZ = initOpen && initialState?.discPopped ? mediaBaseZ + 12 * MM_SCALE : mediaBaseZ;
  for (const prop of mediaProps) {
    prop.position.z = curZ;
  }
  let curRot = 0;

  return {
    group: g,
    updatePop(dt, isOpen, popped) {
      const targetZ = isOpen && popped ? mediaBaseZ + 12 * MM_SCALE : mediaBaseZ;
      const [nextZ, movedZ] = stepDamp(curZ, targetZ, dt, 8);
      curZ = nextZ;
      const spinning = design.mediaHolder === "optical_disc" && isOpen && popped;
      if (spinning) {
        curRot = (curRot + dt * 0.55) % (Math.PI * 2);
      }
      for (const prop of mediaProps) {
        prop.position.z = curZ;
        if (spinning) {
          prop.rotation.z = curRot;
        }
      }
      return movedZ || spinning;
    },
    updateDiscTexture(discTex) {
      swapMaterialTexture(discTopMat, discTex);
    },
  };
}

function buildBlurayOrDvdCase(
  isBluray: boolean,
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  const spec = isBluray ? PHYSICAL_SPECS.bluray : PHYSICAL_SPECS.dvd;
  const root = new THREE.Group();
  const w = spec.outerWidthMm * MM_SCALE;
  const h = spec.outerHeightMm * MM_SCALE;
  const d = spec.outerDepthMm * MM_SCALE;
  const halfD = d * 0.5;
  const wall = spec.wallThicknessMm * MM_SCALE;
  const backPlateT = wall;
  const frontPlateT = wall;

  const plasticColor = new THREE.Color(
    design.casePlasticColor || (isBluray ? "#0b3d91" : "#14161c"),
  );
  const plasticMat = new THREE.MeshPhysicalMaterial({
    color: plasticColor,
    roughness: 0.28,
    metalness: 0.03,
    clearcoat: 0.65,
    clearcoatRoughness: 0.2,
    transparent: isBluray,
    opacity: isBluray ? 0.92 : 0.99,
  });

  const sleeveMat = new THREE.MeshPhysicalMaterial({
    color: 0xffffff,
    transparent: true,
    opacity: 0.09,
    roughness: 0.06,
    clearcoat: 1.0,
    depthWrite: false,
    polygonOffset: true,
    polygonOffsetFactor: -2,
    polygonOffsetUnits: -2,
  });

  // 1. Solid Back Tray Half (Z in [-halfD, 0]) — zero open perimeter gaps
  const backHalf = new THREE.Group();
  root.add(backHalf);

  const backPlate = new THREE.Mesh(new THREE.BoxGeometry(w, h, backPlateT), plasticMat);
  backPlate.position.set(0, 0, -halfD + backPlateT * 0.5);
  backHalf.add(backPlate);

  // Enclosed perimeter walls on Back Half (top, bottom, right, spine-side inner rib)
  const backWallD = halfD;
  const topWallB = new THREE.Mesh(new THREE.BoxGeometry(w, wall, backWallD), plasticMat);
  topWallB.position.set(0, h * 0.5 - wall * 0.5, -backWallD * 0.5);
  const botWallB = new THREE.Mesh(new THREE.BoxGeometry(w, wall, backWallD), plasticMat);
  botWallB.position.set(0, -h * 0.5 + wall * 0.5, -backWallD * 0.5);
  const rightWallB = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, backWallD),
    plasticMat,
  );
  rightWallB.position.set(w * 0.5 - wall * 0.5, 0, -backWallD * 0.5);
  const leftRimB = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, backWallD * 0.85),
    plasticMat,
  );
  leftRimB.position.set(-w * 0.5 + wall * 0.5, 0, -backWallD * 0.575);
  backHalf.add(topWallB, botWallB, rightWallB, leftRimB);

  // Solid full-depth outer Spine wall bridging [-halfD, +halfD]
  const spineWall = new THREE.Mesh(new THREE.BoxGeometry(wall, h, d), plasticMat);
  spineWall.position.set(-w * 0.5 + wall * 0.5, 0, 0);
  backHalf.add(spineWall);

  // Blu-ray distinctive translucent top banner lip split cleanly on back & lid without coplanar crossing at Z = 0
  if (isBluray) {
    const lipH = PHYSICAL_SPECS.mediaHolder.blurayBannerLipHMm * MM_SCALE;
    const bdLipBack = new THREE.Mesh(
      new THREE.BoxGeometry(w + 0.008, lipH, halfD - 0.002),
      plasticMat,
    );
    bdLipBack.position.set(0, h * 0.5 - lipH * 0.5, -halfD * 0.5 - 0.001);
    backHalf.add(bdLipBack);
  }

  // Back & Spine recessed artwork + protective outer clear sleeve
  const backMat = createPaperMaterial(textures.back, design.finishStyle);
  const backArt = new THREE.Mesh(
    new THREE.PlaneGeometry(w - wall * 1.4, h - wall * 1.4),
    backMat,
  );
  backArt.rotation.y = Math.PI;
  backArt.position.set(0, 0, -halfD - 0.005);
  backHalf.add(backArt);

  const backSleeve = new THREE.Mesh(new THREE.PlaneGeometry(w, h), sleeveMat);
  backSleeve.rotation.y = Math.PI;
  backSleeve.position.set(0, 0, -halfD - 0.01);
  backSleeve.renderOrder = 2;
  backHalf.add(backSleeve);

  const spineMat = createPaperMaterial(textures.spine, design.finishStyle);
  const spineArt = new THREE.Mesh(
    new THREE.PlaneGeometry(d - 2 * MM_SCALE, h - wall * 1.4),
    spineMat,
  );
  spineArt.rotation.y = -Math.PI * 0.5;
  spineArt.position.set(-w * 0.5 - 0.005, 0, 0);
  backHalf.add(spineArt);

  const spineSleeve = new THREE.Mesh(new THREE.PlaneGeometry(d, h), sleeveMat);
  spineSleeve.rotation.y = -Math.PI * 0.5;
  spineSleeve.position.set(-w * 0.5 - 0.01, 0, 0);
  spineSleeve.renderOrder = 2;
  backHalf.add(spineSleeve);

  // Modular internal media tray seated inside Back Half
  const trayHandle = buildModularMediaTray3D(
    design,
    textures,
    plasticMat,
    w - wall * 2.5,
    h - wall * 2.5,
    -halfD + backPlateT,
    halfD - backPlateT,
    false,
    initialState,
  );
  backHalf.add(trayHandle.group);

  // 2. Solid Hinged Front Lid Half (Z in [0, +halfD]), pivoted cleanly at left spine edge (-w/2, 0, 0)
  const frontPivot = new THREE.Group();
  frontPivot.position.set(-w * 0.5, 0, 0);
  root.add(frontPivot);

  const lidPlate = new THREE.Mesh(new THREE.BoxGeometry(w, h, frontPlateT), plasticMat);
  lidPlate.position.set(w * 0.5, 0, halfD - frontPlateT * 0.5);
  frontPivot.add(lidPlate);

  // Enclosed perimeter walls on Front Lid meeting Back Half flush at Z = 0
  const topWallF = new THREE.Mesh(new THREE.BoxGeometry(w, wall, halfD), plasticMat);
  topWallF.position.set(w * 0.5, h * 0.5 - wall * 0.5, halfD * 0.5);
  const botWallF = new THREE.Mesh(new THREE.BoxGeometry(w, wall, halfD), plasticMat);
  botWallF.position.set(w * 0.5, -h * 0.5 + wall * 0.5, halfD * 0.5);
  const rightWallF = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, halfD),
    plasticMat,
  );
  rightWallF.position.set(w - wall * 0.5, 0, halfD * 0.5);
  frontPivot.add(topWallF, botWallF, rightWallF);

  if (isBluray) {
    const lipH = PHYSICAL_SPECS.mediaHolder.blurayBannerLipHMm * MM_SCALE;
    const bdLipFront = new THREE.Mesh(
      new THREE.BoxGeometry(w + 0.008, lipH, halfD - 0.002),
      plasticMat,
    );
    bdLipFront.position.set(w * 0.5, h * 0.5 - lipH * 0.5, halfD * 0.5 + 0.001);
    frontPivot.add(bdLipFront);
  }

  // Interior booklet/manual retention clips inside front lid
  for (const cy of [-h * 0.28, h * 0.28]) {
    const clip = new THREE.Mesh(
      new THREE.BoxGeometry(12 * MM_SCALE, 5 * MM_SCALE, 2.2 * MM_SCALE),
      plasticMat,
    );
    clip.position.set(w * 0.86, cy, halfD - frontPlateT - 1.1 * MM_SCALE);
    frontPivot.add(clip);
  }

  // Front wrap artwork + outer clear protective film
  const frontMat = createPaperMaterial(textures.front, design.finishStyle);
  const frontArt = new THREE.Mesh(
    new THREE.PlaneGeometry(w - wall * 1.4, h - wall * 1.4),
    frontMat,
  );
  frontArt.position.set(w * 0.5, 0, halfD + 0.005);
  frontPivot.add(frontArt);

  const frontSleeve = new THREE.Mesh(new THREE.PlaneGeometry(w, h), sleeveMat);
  frontSleeve.position.set(w * 0.5, 0, halfD + 0.01);
  frontSleeve.renderOrder = 2;
  frontPivot.add(frontSleeve);

  const clampedInitDeg = Math.max(0, Math.min(120, initialState?.openAngleDeg ?? 0));
  let curOpenAngle = -(clampedInitDeg * Math.PI) / 180;
  frontPivot.rotation.y = curOpenAngle;

  return {
    group: root,
    updateAnimation(dt, state) {
      const clampedDeg = Math.max(0, Math.min(120, state.openAngleDeg));
      const targetAngle = -(clampedDeg * Math.PI) / 180;
      const [nextAngle, movedAngle] = stepDamp(curOpenAngle, targetAngle, dt, 8);
      curOpenAngle = nextAngle;
      frontPivot.rotation.y = curOpenAngle;

      const movedTray = trayHandle.updatePop(dt, clampedDeg > 15, state.discPopped);
      return movedAngle || movedTray;
    },
    updateTextures(next) {
      swapMaterialTexture(frontMat, next.front);
      swapMaterialTexture(backMat, next.back);
      swapMaterialTexture(spineMat, next.spine);
      trayHandle.updateDiscTexture(next.disc);
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildCdJewelCase(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  const spec = PHYSICAL_SPECS.cdJewel;
  const root = new THREE.Group();
  const w = spec.outerWidthMm * MM_SCALE;
  const h = spec.outerHeightMm * MM_SCALE;
  const d = spec.outerDepthMm * MM_SCALE;
  const backD = spec.backDepthMm * MM_SCALE;
  const frontD = spec.frontDepthMm * MM_SCALE;
  const wall = spec.wallThicknessMm * MM_SCALE;
  const splitZ = -d * 0.5 + backD; // Exact flush seam between enclosed base and lid

  const acrylicMat = new THREE.MeshPhysicalMaterial({
    color: new THREE.Color(design.casePlasticColor || "#e2e8f0"),
    transparent: true,
    opacity: 0.34,
    roughness: 0.06,
    metalness: 0.04,
    clearcoat: 1.0,
    clearcoatRoughness: 0.04,
  });

  const trayPlasticMat = new THREE.MeshStandardMaterial({
    color: 0x161922,
    roughness: 0.52,
    metalness: 0.12,
  });

  // 1. Completely Enclosed Clear Acrylic Base (Z in [-d/2, splitZ])
  const baseGroup = new THREE.Group();
  root.add(baseGroup);

  const backPlate = new THREE.Mesh(new THREE.BoxGeometry(w, h, wall), acrylicMat);
  backPlate.position.set(0, 0, -d * 0.5 + wall * 0.5);
  baseGroup.add(backPlate);

  // Solid clear perimeter walls on Base
  const baseTop = new THREE.Mesh(new THREE.BoxGeometry(w, wall, backD), acrylicMat);
  baseTop.position.set(0, h * 0.5 - wall * 0.5, -d * 0.5 + backD * 0.5);
  const baseBot = new THREE.Mesh(new THREE.BoxGeometry(w, wall, backD), acrylicMat);
  baseBot.position.set(0, -h * 0.5 + wall * 0.5, -d * 0.5 + backD * 0.5);
  const baseLeft = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, backD),
    acrylicMat,
  );
  baseLeft.position.set(-w * 0.5 + wall * 0.5, 0, -d * 0.5 + backD * 0.5);
  const baseRight = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, backD),
    acrylicMat,
  );
  baseRight.position.set(w * 0.5 - wall * 0.5, 0, -d * 0.5 + backD * 0.5);
  baseGroup.add(baseTop, baseBot, baseLeft, baseRight);

  // Back inlay & dual spine paper strips inside clear case
  const cdLay = PHYSICAL_SPECS.cdJewelLayout;
  const backMat = createPaperMaterial(textures.back, design.finishStyle);
  const backInlay = new THREE.Mesh(
    new THREE.PlaneGeometry(cdLay.backInlayWidthMm * MM_SCALE, cdLay.trayHeightMm * MM_SCALE),
    backMat,
  );
  backInlay.rotation.y = Math.PI;
  backInlay.position.set(0, 0, -d * 0.5 + wall + 0.002);
  baseGroup.add(backInlay);

  const spineMat = createPaperMaterial(textures.spine, design.finishStyle);
  for (const [sx, rotY] of [
    [-w * 0.5 + wall + 0.003, -Math.PI * 0.5],
    [w * 0.5 - wall - 0.003, Math.PI * 0.5],
  ] as const) {
    const spine = new THREE.Mesh(
      new THREE.PlaneGeometry(spec.spineWidthMm * MM_SCALE, cdLay.trayHeightMm * MM_SCALE),
      spineMat,
    );
    spine.rotation.y = rotY;
    spine.position.set(sx, 0, -d * 0.5 + backD * 0.5);
    baseGroup.add(spine);
  }

  // Opaque Inner Tray Base + Modular Media Holder
  const innerTrayFloor = new THREE.Mesh(
    new THREE.BoxGeometry(w - wall * 2.2, h - wall * 2.2, wall),
    trayPlasticMat,
  );
  innerTrayFloor.position.set(0, 0, -d * 0.5 + wall * 1.6);
  baseGroup.add(innerTrayFloor);

  const trayHandle = buildModularMediaTray3D(
    design,
    textures,
    trayPlasticMat,
    w - wall * 2.6,
    h - wall * 2.6,
    -d * 0.5 + wall * 2.1,
    backD - wall * 2.2,
    true,
    initialState,
  );
  baseGroup.add(trayHandle.group);

  // 2. Enclosed Hinged Clear Acrylic Front Lid (Z in [splitZ, +d/2])
  const frontPivot = new THREE.Group();
  frontPivot.position.set(-w * 0.5, 0, splitZ);
  root.add(frontPivot);

  const lidPlate = new THREE.Mesh(new THREE.BoxGeometry(w, h, wall), acrylicMat);
  lidPlate.position.set(w * 0.5, 0, frontD - wall * 0.5);
  frontPivot.add(lidPlate);

  // Solid perimeter flanges on lid closing flush against base
  const lidTop = new THREE.Mesh(new THREE.BoxGeometry(w, wall, frontD), acrylicMat);
  lidTop.position.set(w * 0.5, h * 0.5 - wall * 0.5, frontD * 0.5);
  const lidBot = new THREE.Mesh(new THREE.BoxGeometry(w, wall, frontD), acrylicMat);
  lidBot.position.set(w * 0.5, -h * 0.5 + wall * 0.5, frontD * 0.5);
  const lidRight = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, frontD),
    acrylicMat,
  );
  lidRight.position.set(w - wall * 0.5, 0, frontD * 0.5);
  const lidLeftHinge = new THREE.Mesh(
    new THREE.BoxGeometry(wall, h - wall * 2, frontD),
    acrylicMat,
  );
  lidLeftHinge.position.set(wall * 0.5, 0, frontD * 0.5);
  frontPivot.add(lidTop, lidBot, lidRight, lidLeftHinge);

  // Square booklet tucked inside front lid rails
  const frontMat = createPaperMaterial(textures.front, design.finishStyle);
  const booklet = new THREE.Mesh(
    new THREE.PlaneGeometry(cdLay.bookletSizeMm * MM_SCALE, cdLay.bookletSizeMm * MM_SCALE),
    frontMat,
  );
  booklet.position.set(w * 0.53, 0, frontD - wall - 0.004);
  frontPivot.add(booklet);

  const clampedInitDeg = Math.max(0, Math.min(120, initialState?.openAngleDeg ?? 0));
  let curOpenAngle = -(clampedInitDeg * Math.PI) / 180;
  frontPivot.rotation.y = curOpenAngle;

  return {
    group: root,
    updateAnimation(dt, state) {
      const clampedDeg = Math.max(0, Math.min(120, state.openAngleDeg));
      const targetAngle = -(clampedDeg * Math.PI) / 180;
      const [nextAngle, movedAngle] = stepDamp(curOpenAngle, targetAngle, dt, 8);
      curOpenAngle = nextAngle;
      frontPivot.rotation.y = curOpenAngle;

      const movedTray = trayHandle.updatePop(dt, clampedDeg > 15, state.discPopped);
      return movedAngle || movedTray;
    },
    updateTextures(next) {
      swapMaterialTexture(frontMat, next.front);
      swapMaterialTexture(backMat, next.back);
      swapMaterialTexture(spineMat, next.spine);
      trayHandle.updateDiscTexture(next.disc);
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildGameCardModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  const cardSpec = PHYSICAL_SPECS.gameCard;
  const root = new THREE.Group();
  const cardHolder = new THREE.Group();
  root.add(cardHolder);

  const w = cardSpec.widthMm * MM_SCALE * 1.6;
  const h = cardSpec.heightMm * MM_SCALE * 1.6;
  const layerThickness = design.cardstockThicknessMm * MM_SCALE * 1.6;
  const edgeMat = new THREE.MeshStandardMaterial({
    color: new THREE.Color(design.palette.surfaceAlt || "#181b22"),
    roughness: 0.85,
  });
  for (const side of [-1, 1]) {
    const layer = new THREE.Mesh(new THREE.BoxGeometry(w, h, layerThickness), edgeMat);
    layer.name = side === 1 ? "card-front-layer" : "card-back-layer";
    layer.position.z = side * layerThickness * 0.5;
    cardHolder.add(layer);
  }
  const zOff = layerThickness + 0.0001;

  const frontMat = createPaperMaterial(textures.front, design.finishStyle);
  const frontFace = new THREE.Mesh(new THREE.PlaneGeometry(w, h), frontMat);
  frontFace.position.z = zOff;
  cardHolder.add(frontFace);

  const backMat = createPaperMaterial(textures.back, design.finishStyle);
  const backFace = new THREE.Mesh(new THREE.PlaneGeometry(w, h), backMat);
  backFace.rotation.y = Math.PI;
  backFace.position.z = -zOff;
  cardHolder.add(backFace);

  let curRotY = initialState?.isFlipped ? Math.PI : 0;
  cardHolder.rotation.y = curRotY;

  return {
    group: root,
    updateAnimation(dt, state) {
      const targetRot = state.isFlipped ? Math.PI : 0;
      const [nextRot, moved] = stepDamp(curRotY, targetRot, dt, 7);
      curRotY = nextRot;
      cardHolder.rotation.y = curRotY;
      return moved;
    },
    updateTextures(next) {
      swapMaterialTexture(frontMat, next.front);
      swapMaterialTexture(backMat, next.back);
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function createTaperedFlapMesh(
  baseW: number,
  flapH: number,
  taper: number,
  thick: number,
  mat: THREE.Material,
): THREE.Mesh {
  const shape = new THREE.Shape();
  shape.moveTo(-baseW * 0.5, 0);
  shape.lineTo(baseW * 0.5, 0);
  for (const fraction of [0.5, 0.625, 0.75]) {
    shape.lineTo(baseW * 0.5 - taper * fraction, flapH * fraction);
  }
  shape.lineTo(baseW * 0.5 - taper, flapH);
  shape.lineTo(-baseW * 0.5 + taper, flapH);
  for (const fraction of [0.75, 0.625, 0.5]) {
    shape.lineTo(-baseW * 0.5 + taper * fraction, flapH * fraction);
  }
  shape.closePath();

  const geo = new THREE.ExtrudeGeometry(shape, { depth: thick, bevelEnabled: false });
  geo.translate(0, 0, -thick * 0.5);
  return new THREE.Mesh(geo, mat);
}

function buildPapercraftInsertModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  const root = new THREE.Group();
  const layout = papercraftLayout(design);
  const w = layout.panelWidth * MM_SCALE;
  const h = layout.panelHeight * MM_SCALE;
  const thick = design.cardstockThicknessMm * MM_SCALE;
  const spine = layout.spine * MM_SCALE;
  const flapSpine = layout.flapSpine * MM_SCALE;
  const flapLength = 12 * MM_SCALE;
  const tabWidth = 8 * MM_SCALE;
  const tabHeight = 32 * MM_SCALE;

  const cardStockMat = new THREE.MeshStandardMaterial({
    color: new THREE.Color(design.palette.surfaceAlt || "#181b22"),
    roughness: 0.82,
    metalness: 0.04,
  });
  const backShape = new THREE.Shape();
  backShape.moveTo(-w * 0.5, -h * 0.5);
  backShape.lineTo(w * 0.5, -h * 0.5);
  backShape.lineTo(w * 0.5, h * 0.5);
  backShape.lineTo(-w * 0.5, h * 0.5);
  backShape.closePath();
  const slitX = -w * 0.5 + 5 * MM_SCALE;
  const slit = new THREE.Path();
  const slitHalfWidth = (thick + 0.2 * MM_SCALE) * 0.5;
  slit.moveTo(slitX - slitHalfWidth, -15 * MM_SCALE);
  slit.lineTo(slitX - slitHalfWidth, 15 * MM_SCALE);
  slit.lineTo(slitX + slitHalfWidth, 15 * MM_SCALE);
  slit.lineTo(slitX + slitHalfWidth, -15 * MM_SCALE);
  slit.closePath();
  backShape.holes.push(slit);
  const backGeometry = new THREE.ExtrudeGeometry(backShape, { depth: thick, bevelEnabled: false });
  backGeometry.translate(0, 0, -thick * 0.5);
  const backPanel = new THREE.Mesh(backGeometry, cardStockMat);
  backPanel.name = "fold-center-panel";
  root.add(backPanel);
  const backMat = createPaperMaterial(textures.back, design.finishStyle);
  const backArtGeometry = new THREE.ShapeGeometry(backShape);
  const backPositions = backArtGeometry.getAttribute("position");
  const backUvs = backArtGeometry.getAttribute("uv");
  for (let i = 0; i < backPositions.count; i++) {
    backUvs.setXY(i, 0.5 - backPositions.getX(i) / w, 0.5 + backPositions.getY(i) / h);
  }
  backMat.side = THREE.BackSide;
  const backArt = new THREE.Mesh(backArtGeometry, backMat);
  backArt.position.z = -thick * 0.5 - 0.0001;
  root.add(backArt);

  let propObj: THREE.Object3D;
  let discTopMat: THREE.MeshPhysicalMaterial | undefined;
  if (design.mediaHolder === "micro_sd") {
    const cards = new THREE.Group();
    const offsets = design.microSdBackupSlot
      ? [-PHYSICAL_SPECS.mediaHolder.papercraftMicroSdDualOffsetMm, PHYSICAL_SPECS.mediaHolder.papercraftMicroSdDualOffsetMm]
      : [0];
    for (const offset of offsets) {
      const card = buildMicroSdProp();
      card.position.x = offset * MM_SCALE;
      cards.add(card);
    }
    propObj = cards;
  } else if (design.mediaHolder === "full_sd") {
    propObj = buildFullSdProp();
  } else if (design.mediaHolder === "modular_usb") {
    propObj = buildUsbFlashProp(design);
  } else {
    const builtDisc = buildOpticalDiscMesh(textures.disc);
    discTopMat = builtDisc.topMaterial;
    propObj = builtDisc.group;
  }
  propObj.name = "fold-media";
  propObj.updateMatrixWorld(true);
  const propBounds = new THREE.Box3().setFromObject(propObj);
  propObj.position.z = thick * 0.5 + 0.1 * MM_SCALE - propBounds.min.z;
  root.add(propObj);
  if (design.mediaHolder !== "optical_disc") {
    const mediaWidth = design.mediaHolder === "micro_sd"
      ? PHYSICAL_SPECS.mediaHolder.microSdCardWMm +
        (design.microSdBackupSlot ? 2 * PHYSICAL_SPECS.mediaHolder.papercraftMicroSdDualOffsetMm : 0)
      : design.mediaHolder === "full_sd"
        ? PHYSICAL_SPECS.mediaHolder.fullSdCardWMm
        : design.usbCradle.bodyWidthMm;
    const span = (mediaWidth + 1) * MM_SCALE;
    const mediaTop = propObj.position.z + propBounds.max.z;
    const strapTop = new THREE.Mesh(new THREE.BoxGeometry(span, 8 * MM_SCALE, thick), cardStockMat);
    strapTop.name = "fold-media-strap";
    strapTop.position.z = mediaTop + 0.2 * MM_SCALE + thick * 0.5;
    root.add(strapTop);
    for (const sign of [-1, 1]) {
      const side = new THREE.Mesh(
        new THREE.BoxGeometry(thick, 8 * MM_SCALE, mediaTop - thick * 0.5 + 0.2 * MM_SCALE),
        cardStockMat,
      );
      side.position.set(sign * span * 0.5, 0, (mediaTop + thick * 0.5 + 0.2 * MM_SCALE) * 0.5);
      root.add(side);
      const foot = new THREE.Mesh(new THREE.BoxGeometry(6 * MM_SCALE, 8 * MM_SCALE, thick), cardStockMat);
      foot.position.set(sign * (span * 0.5 + 3 * MM_SCALE), 0, thick);
      root.add(foot);
    }
  }

  const flapPivots: Array<{ outer: THREE.Group; inner: THREE.Group; sign: number }> = [];
  for (const sign of [-1, 1]) {
    const outer = new THREE.Group();
    outer.position.y = sign * h * 0.5;
    root.add(outer);
    const gusset = new THREE.Mesh(new THREE.BoxGeometry(w, flapSpine, thick), cardStockMat);
    gusset.position.y = sign * flapSpine * 0.5;
    outer.add(gusset);
    const inner = new THREE.Group();
    inner.position.y = sign * flapSpine;
    outer.add(inner);
    const lip = new THREE.Mesh(new THREE.BoxGeometry(w, flapLength, thick), cardStockMat);
    lip.name = sign === 1 ? "fold-top-flap" : "fold-bottom-flap";
    lip.position.y = sign * flapLength * 0.5;
    inner.add(lip);
    flapPivots.push({ outer, inner, sign });
  }

  const spinePivot = new THREE.Group();
  spinePivot.name = "fold-spine-pivot";
  spinePivot.position.x = w * 0.5;
  root.add(spinePivot);
  const spineBoard = new THREE.Mesh(new THREE.BoxGeometry(spine, h, thick), cardStockMat);
  spineBoard.name = "fold-spine";
  spineBoard.position.x = spine * 0.5;
  spinePivot.add(spineBoard);
  const coverPivot = new THREE.Group();
  coverPivot.name = "fold-cover-pivot";
  coverPivot.position.x = spine;
  spinePivot.add(coverPivot);
  const cover = new THREE.Mesh(new THREE.BoxGeometry(w, h, thick), cardStockMat);
  cover.name = "fold-outer-cover";
  cover.position.x = w * 0.5;
  coverPivot.add(cover);
  const frontMat = createPaperMaterial(textures.front, design.finishStyle);
  const frontArt = new THREE.Mesh(new THREE.PlaneGeometry(w, h), frontMat);
  frontArt.position.set(w * 0.5, 0, -thick * 0.5 - 0.0001);
  frontArt.rotation.y = Math.PI;
  coverPivot.add(frontArt);

  const returnPivot = new THREE.Group();
  returnPivot.name = "fold-return-pivot";
  returnPivot.position.x = w;
  coverPivot.add(returnPivot);
  const returnBoard = new THREE.Mesh(new THREE.BoxGeometry(flapSpine, tabHeight, thick), cardStockMat);
  returnBoard.position.x = flapSpine * 0.5;
  returnPivot.add(returnBoard);
  const tabPivot = new THREE.Group();
  tabPivot.position.x = flapSpine;
  returnPivot.add(tabPivot);
  const tab = createTaperedFlapMesh(tabHeight, tabWidth, 2 * MM_SCALE, thick, cardStockMat);
  tab.name = "fold-lock-tab";
  tab.rotation.z = -Math.PI * 0.5;
  tabPivot.add(tab);
  const tabPositions = tab.geometry.getAttribute("position");
  const tabOriginalZ = Array.from({ length: tabPositions.count }, (_, i) => tabPositions.getZ(i));

  function applyFoldPose(f: number) {
    const flaps = smoothstep(0.0, 0.35, f);
    const close = smoothstep(0.3, 0.8, f);
    const lock = smoothstep(0.76, 1.0, f);
    for (const { outer, inner, sign } of flapPivots) {
      outer.rotation.x = sign * flaps * Math.PI * 0.5;
      inner.rotation.x = sign * flaps * Math.PI * 0.5;
    }
    spinePivot.rotation.y = -close * Math.PI * 0.5;
    coverPivot.rotation.y = -close * Math.PI * 0.5;
    returnPivot.rotation.y = -lock * Math.PI * 0.5;
    tabPivot.rotation.y = -lock * Math.PI * 0.5;
    for (let i = 0; i < tabPositions.count; i++) {
      const tucked = smoothstep(4 * MM_SCALE, 6 * MM_SCALE, tabPositions.getY(i));
      tabPositions.setZ(i, tabOriginalZ[i] - lock * tucked * thick * 2);
    }
    tabPositions.needsUpdate = true;
    tab.geometry.computeVertexNormals();
  }

  let curFold = Math.max(0, Math.min(1, initialState?.foldProgress ?? 0.35));
  applyFoldPose(curFold);

  return {
    group: root,
    updateAnimation(dt, state) {
      const targetFold = Math.max(0, Math.min(1, state.foldProgress));
      const [nextFold, moved] = stepDamp(curFold, targetFold, dt, 8);
      curFold = nextFold;
      applyFoldPose(curFold);
      return moved;
    },
    updateTextures(next) {
      swapMaterialTexture(frontMat, next.front);
      swapMaterialTexture(backMat, next.back);
      swapMaterialTexture(discTopMat, next.disc);
    },
    dispose() {
      disposeGroup(root);
    },
  };
}

function buildStickerSheetModel(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  const stk = PHYSICAL_SPECS.stickerSheet;
  const root = new THREE.Group();

  const sheetGroup = new THREE.Group();
  root.add(sheetGroup);

  const pageW = stk.pageWidthMm * MM_SCALE * 0.85;
  const pageH = stk.pageHeightMm * MM_SCALE * 0.85;
  const sheetMat = new THREE.MeshPhysicalMaterial({
    map: textures.stickerSheet,
    roughness: 0.35,
    clearcoat: 0.5,
  });
  sheetGroup.add(new THREE.Mesh(new THREE.BoxGeometry(pageW, pageH, 0.02), sheetMat));

  const stickerMat = new THREE.MeshPhysicalMaterial({
    color: 0xffffff,
    transparent: true,
    opacity: 0.14,
    roughness: 0.08,
    clearcoat: 1.0,
    depthWrite: false,
  });
  for (const zone of stk.zones) {
    const rw = (zone.wMm / stk.pageWidthMm) * pageW;
    const rh = (zone.hMm / stk.pageHeightMm) * pageH;
    const cx = ((zone.xMm + zone.wMm * 0.5) / stk.pageWidthMm - 0.5) * pageW;
    const cy = (0.5 - (zone.yMm + zone.hMm * 0.5) / stk.pageHeightMm) * pageH;
    const decal = new THREE.Mesh(new THREE.BoxGeometry(rw, rh, 0.018), stickerMat);
    decal.position.set(cx, cy, 0.018);
    sheetGroup.add(decal);
  }

  const appliedGroup = new THREE.Group();
  appliedGroup.visible = Boolean(initialState?.appliedStickers);
  sheetGroup.visible = !appliedGroup.visible;
  root.add(appliedGroup);

  let usbLblMat: THREE.MeshPhysicalMaterial | undefined;
  const usb = buildUsbFlashProp(design, textures.spine, (m) => {
    usbLblMat = m;
  });
  usb.scale.setScalar(2.4);
  usb.position.set(-1.3, 0, 0);
  appliedGroup.add(usb);

  let sdLblMat: THREE.MeshPhysicalMaterial | undefined;
  const microSd = buildMicroSdProp(textures.front, (m) => {
    sdLblMat = m;
  });
  microSd.scale.setScalar(3.4);
  microSd.position.set(0, -0.35, 0.25);
  appliedGroup.add(microSd);

  const builtDisc = buildOpticalDiscMesh(
    textures.disc,
    PHYSICAL_SPECS.mediaHolder.discDiameterMm * 0.5,
  );
  builtDisc.group.scale.setScalar(0.85);
  builtDisc.group.position.set(1.25, 0, 0);
  appliedGroup.add(builtDisc.group);

  let lastApplied = Boolean(initialState?.appliedStickers);

  return {
    group: root,
    updateAnimation(dt, state) {
      const toggled = lastApplied !== state.appliedStickers;
      lastApplied = state.appliedStickers;
      sheetGroup.visible = !state.appliedStickers;
      appliedGroup.visible = state.appliedStickers;
      if (state.appliedStickers) {
        builtDisc.group.rotation.z = (builtDisc.group.rotation.z + dt * 0.25) % (Math.PI * 2);
        return true;
      }
      return toggled;
    },
    updateTextures(next) {
      swapMaterialTexture(sheetMat, next.stickerSheet);
      swapMaterialTexture(usbLblMat, next.spine);
      swapMaterialTexture(sdLblMat, next.front);
      swapMaterialTexture(builtDisc.topMaterial, next.disc);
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

export function buildPrintableCaseModel(
  design: BoxArtDesign,
  printable: PrintableCase,
  textures: PhysicalModelTextures,
  artwork: boolean,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  if (!artwork) {
    const root = new THREE.Group();
    const material = new THREE.MeshStandardMaterial({ color: "#c2c6cb", roughness: 0.8 });
    let nextX = 0;
    for (const part of printable.printParts) {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", new THREE.Float32BufferAttribute(part.verticesMm.flat(), 3));
      geometry.setIndex(part.triangles.flat());
      geometry.computeVertexNormals();
      geometry.computeBoundingBox();
      const bounds = geometry.boundingBox!;
      const mesh = new THREE.Mesh(geometry, material);
      mesh.name = `printable-${part.name}`;
      mesh.position.set(nextX - bounds.min.x, -bounds.min.y, 0);
      root.add(mesh);
      nextX += bounds.max.x - bounds.min.x + 5;
    }
    const bounds = new THREE.Box3().setFromObject(root);
    const center = bounds.getCenter(new THREE.Vector3());
    root.position.copy(center).negate();
    const view = new THREE.Group();
    view.scale.setScalar(MM_SCALE);
    view.rotation.x = -Math.PI / 2;
    view.add(root);
    return {
      group: view,
      updateAnimation: () => false,
      updateTextures: () => {},
      dispose: () => disposeGroup(view),
    };
  }
  const w = printable.outerWidthMm;
  const h = printable.outerHeightMm;
  const depth = printable.outerDepthMm;
  const holder = printable.parts.find((part) => part.name === "holder");
  const lidPart = printable.parts.find((part) => part.name === "lid");
  if (!holder || !lidPart) {
    throw new Error("Printable case is missing its lid or modular media holder");
  }
  const mediaFloor = holder.assemblyTransform[14];
  const mediaX = holder.assemblyTransform[12];
  const mediaY = holder.assemblyTransform[13];
  const mh = PHYSICAL_SPECS.mediaHolder;
  const usb = {
    ...design.usbCradle,
    bodyWidthMm: Math.max(mh.usbWidthMinMm, Math.min(mh.usbWidthMaxMm, design.usbCradle.bodyWidthMm)),
    bodyThicknessMm: Math.max(mh.usbThicknessMinMm, Math.min(mh.usbThicknessMaxMm, design.usbCradle.bodyThicknessMm)),
    bodyLengthMm: Math.max(mh.usbLengthMinMm, Math.min(mh.usbLengthMaxMm, design.usbCradle.bodyLengthMm)),
  };
  const usbConnectorThickness = (usb.connector === "usb_c"
    ? PHYSICAL_SPECS.mediaHolder.usbCSocketTMm : PHYSICAL_SPECS.mediaHolder.usbASocketTMm) - 0.5;
  const usbLift = Math.max(0, (usbConnectorThickness - usb.bodyThicknessMm) / 2);
  const root = new THREE.Group();
  root.scale.setScalar(MM_SCALE);
  root.position.set(-w * MM_SCALE / 2, -h * MM_SCALE / 2, -depth * MM_SCALE / 2);
  const material = new THREE.MeshStandardMaterial({
    color: artwork ? design.casePlasticColor : "#c2c6cb",
    roughness: artwork ? 0.48 : 0.8,
  });
  const hinge = new THREE.Group();
  hinge.position.fromArray(printable.hingeOriginMm);
  root.add(hinge);

  let bodyBounds: THREE.Box3 | null = null;
  for (const part of printable.parts) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(part.verticesMm.flat(), 3));
    geometry.setIndex(part.triangles.flat());
    geometry.computeVertexNormals();
    if (part.name === "body") {
      geometry.computeBoundingBox();
      bodyBounds = geometry.boundingBox;
    }
    const mesh = new THREE.Mesh(geometry, material);
    mesh.name = `printable-${part.name}`;
    const transform = new THREE.Matrix4().fromArray(part.assemblyTransform);
    if (part.name === "lid") {
      transform.premultiply(new THREE.Matrix4().makeTranslation(
        -printable.hingeOriginMm[0], -printable.hingeOriginMm[1], -printable.hingeOriginMm[2],
      ));
      hinge.add(mesh);
    } else {
      root.add(mesh);
    }
    mesh.matrix.copy(transform);
    mesh.matrixAutoUpdate = false;
  }

  let frontMat: THREE.MeshPhysicalMaterial | undefined;
  let backMat: THREE.MeshPhysicalMaterial | undefined;
  let discMat: THREE.MeshPhysicalMaterial | undefined;
  const media: THREE.Object3D[] = [];
  if (artwork) {
    if (!bodyBounds || bodyBounds.isEmpty()) {
      throw new Error("Printable case is missing its body geometry");
    }
    frontMat = createPaperMaterial(textures.front, design.finishStyle);
    const front = new THREE.Mesh(new THREE.PlaneGeometry(w - 8.0, h - 3.6), frontMat);
    front.name = "printable-front-art";
    front.position.set(w / 2 + 2.2, h / 2, -0.05);
    front.rotation.x = Math.PI;
    front.updateMatrix();
    const frontTransform = new THREE.Matrix4().fromArray(lidPart.assemblyTransform);
    frontTransform.premultiply(new THREE.Matrix4().makeTranslation(
      -printable.hingeOriginMm[0], -printable.hingeOriginMm[1], -printable.hingeOriginMm[2],
    ));
    frontTransform.multiply(front.matrix);
    front.matrix.copy(frontTransform);
    front.matrixAutoUpdate = false;
    hinge.add(front);
    backMat = createPaperMaterial(textures.back, design.finishStyle);
    const back = new THREE.Mesh(new THREE.PlaneGeometry(w - 3.6, bodyBounds.max.y - bodyBounds.min.y), backMat);
    back.name = "printable-back-art";
    back.position.set(w / 2, (bodyBounds.min.y + bodyBounds.max.y) / 2, -0.05);
    back.rotation.y = Math.PI;
    root.add(back);
    if (design.mediaHolder === "optical_disc") {
      const disc = buildOpticalDiscMesh(textures.disc);
      discMat = disc.topMaterial;
      disc.group.scale.setScalar(1 / MM_SCALE);
      disc.group.position.set(mediaX, mediaY, mediaFloor + 4.4);
      media.push(disc.group);
    } else {
      const offsets = design.mediaHolder === "micro_sd" && design.microSdBackupSlot ? [-9.5, 9.5] : [0];
      for (const dx of offsets) {
        const prop = design.mediaHolder === "micro_sd" ? buildMicroSdProp()
          : design.mediaHolder === "full_sd" ? buildFullSdProp() : buildUsbFlashProp({ ...design, usbCradle: usb });
        prop.name = `printable-${design.mediaHolder}-media`;
        const thickness = design.mediaHolder === "micro_sd" ? 1
          : design.mediaHolder === "full_sd" ? 2.1 : usb.bodyThicknessMm;
        prop.scale.setScalar(1 / MM_SCALE);
        prop.position.set(mediaX + dx, mediaY, mediaFloor + 3.8 + thickness / 2);
        if (design.mediaHolder === "modular_usb") {
          prop.position.x += (usb.bodyWidthMm + 0.6) / 2 + 5.3;
          prop.position.z = mediaFloor + thickness / 2 + usbLift;
          prop.rotation.z = Math.PI;
        }
        media.push(prop);
      }
    }
    root.add(...media);
  }

  let currentAngle = -Math.max(0, Math.min(180, initialState?.openAngleDeg ?? 0)) * Math.PI / 180;
  hinge.rotation.y = currentAngle;
  return {
    group: root,
    updateAnimation(dt, state) {
      const target = -Math.max(0, Math.min(180, state.openAngleDeg)) * Math.PI / 180;
      const [next, moved] = stepDamp(currentAngle, target, dt, 8);
      currentAngle = next;
      hinge.rotation.y = next;
      for (const prop of media) {
        const thickness = design.mediaHolder === "optical_disc" ? mediaFloor + 4.4
          : design.mediaHolder === "modular_usb" ? mediaFloor + usb.bodyThicknessMm / 2 + usbLift
          : mediaFloor + 3.8 + (design.mediaHolder === "micro_sd" ? 0.5
            : 1.05);
        prop.position.z = thickness + (state.openAngleDeg > 15 && state.discPopped ? 12 : 0);
      }
      return moved;
    },
    updateTextures(next) {
      swapMaterialTexture(frontMat, next.front);
      swapMaterialTexture(backMat, next.back);
      swapMaterialTexture(discMat, next.disc);
    },
    dispose() { disposeGroup(root); },
  };
}

export function buildPhysicalModelForDesign(
  design: BoxArtDesign,
  textures: PhysicalModelTextures,
  initialState?: PhysicalModelState,
): PhysicalModelHandle {
  switch (design.template) {
    case "bluray_case":
      return buildBlurayOrDvdCase(true, design, textures, initialState);
    case "dvd_case":
      return buildBlurayOrDvdCase(false, design, textures, initialState);
    case "cd_jewel":
      return buildCdJewelCase(design, textures, initialState);
    case "game_card":
      return buildGameCardModel(design, textures, initialState);
    case "papercraft_insert":
      return buildPapercraftInsertModel(design, textures, initialState);
    case "sticker_sheet":
      return buildStickerSheetModel(design, textures, initialState);
  }
}
