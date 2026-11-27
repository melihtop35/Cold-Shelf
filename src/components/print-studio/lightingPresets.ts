import * as THREE from "three";

export type LightingPresetId = "studio" | "warm_shelf" | "cold_vault";

export interface LightingPresetConfig {
  id: LightingPresetId;
  ambientColor: number;
  ambientIntensity: number;
  hemiSkyColor: number;
  hemiGroundColor: number;
  hemiIntensity: number;
  keyColor: number;
  keyIntensity: number;
  keyPosition: [number, number, number];
  fillColor: number;
  fillIntensity: number;
  fillPosition: [number, number, number];
  rimColor: number;
  rimIntensity: number;
  rimPosition: [number, number, number];
  counterRimColor: number;
  counterRimIntensity: number;
  counterRimPosition: [number, number, number];
  environmentIntensity: number;
  exposure: number;
  stageColor: number;
  stageRoughness: number;
  stageMetalness: number;
  bgHex: number;
  stageCssBackground: string;
}

export const LIGHTING_PRESETS: Record<LightingPresetId, LightingPresetConfig> = {
  studio: {
    id: "studio",
    ambientColor: 0xf8fafc,
    ambientIntensity: 0.42,
    hemiSkyColor: 0xf8fafc,
    hemiGroundColor: 0x1e293b,
    hemiIntensity: 0.55,
    keyColor: 0xffffff, // Crisp 6500K softbox
    keyIntensity: 1.75,
    keyPosition: [4.2, 6.2, 5.2],
    fillColor: 0xdbeafe,
    fillIntensity: 0.72,
    fillPosition: [-4.5, 2.2, 4.0],
    rimColor: 0xe2e8f0,
    rimIntensity: 2.1,
    rimPosition: [-3.8, 3.0, -4.2],
    counterRimColor: 0xfef3c7,
    counterRimIntensity: 0.9,
    counterRimPosition: [3.8, 1.5, -3.5],
    environmentIntensity: 0.55,
    exposure: 1.08,
    stageColor: 0x11141c,
    stageRoughness: 0.58,
    stageMetalness: 0.22,
    bgHex: 0x10131a,
    stageCssBackground: "radial-gradient(circle at 50% 35%, #232938 0%, #090b10 78%)",
  },
  warm_shelf: {
    id: "warm_shelf",
    ambientColor: 0xffedd5,
    ambientIntensity: 0.36,
    hemiSkyColor: 0xfef3c7,
    hemiGroundColor: 0x451a03, // Warm wood-toned bounce
    hemiIntensity: 0.68,
    keyColor: 0xffcf8b, // Cozy 3000K tungsten amber overhead/side
    keyIntensity: 2.15,
    keyPosition: [3.2, 6.8, 4.2],
    fillColor: 0xfdba74,
    fillIntensity: 0.85,
    fillPosition: [-4.0, 1.2, 3.6],
    rimColor: 0xf59e0b,
    rimIntensity: 3.1,
    rimPosition: [-3.6, 2.8, -3.4],
    counterRimColor: 0xfbbf24,
    counterRimIntensity: 1.45,
    counterRimPosition: [3.5, 1.2, -3.0],
    environmentIntensity: 0.32,
    exposure: 1.15,
    stageColor: 0x24170e,
    stageRoughness: 0.74,
    stageMetalness: 0.08,
    bgHex: 0x19110b,
    stageCssBackground: "radial-gradient(circle at 50% 30%, #3a2314 0%, #110b07 80%)",
  },
  cold_vault: {
    id: "cold_vault",
    ambientColor: 0xdbeafe,
    ambientIntensity: 0.26,
    hemiSkyColor: 0x93c5fd, // Archival steel-blue 8500K
    hemiGroundColor: 0x090d16,
    hemiIntensity: 0.5,
    keyColor: 0xbae6fd,
    keyIntensity: 2.05,
    keyPosition: [0.5, 7.2, 3.6],
    fillColor: 0x38bdf8,
    fillIntensity: 0.78,
    fillPosition: [-4.6, 1.6, 2.8],
    rimColor: 0x22d3ee, // Sharp cyan rim
    rimIntensity: 3.6,
    rimPosition: [-4.0, 2.6, -3.8],
    counterRimColor: 0xf59e0b, // ColdShelf archival amber counter-rim
    counterRimIntensity: 2.5,
    counterRimPosition: [4.2, 2.2, -3.6],
    environmentIntensity: 0.30,
    exposure: 1.05,
    stageColor: 0x090e18,
    stageRoughness: 0.36,
    stageMetalness: 0.48,
    bgHex: 0x070b13,
    stageCssBackground: "radial-gradient(circle at 50% 28%, #10203a 0%, #05080f 82%)",
  },
};

export interface SceneLightingRefs {
  scene: THREE.Scene | null;
  renderer: THREE.WebGLRenderer | null;
  ambient: THREE.AmbientLight | null;
  hemisphere: THREE.HemisphereLight | null;
  key: THREE.DirectionalLight | null;
  fill: THREE.DirectionalLight | null;
  rim: THREE.PointLight | null;
  counterRim: THREE.PointLight | null;
  stageMaterial: THREE.MeshStandardMaterial | null;
}

export function applyLightingPresetToScene(
  presetId: LightingPresetId,
  refs: SceneLightingRefs,
): LightingPresetConfig {
  const cfg = LIGHTING_PRESETS[presetId];

  if (refs.ambient) {
    refs.ambient.color.setHex(cfg.ambientColor);
    refs.ambient.intensity = cfg.ambientIntensity;
  }
  if (refs.hemisphere) {
    refs.hemisphere.color.setHex(cfg.hemiSkyColor);
    refs.hemisphere.groundColor.setHex(cfg.hemiGroundColor);
    refs.hemisphere.intensity = cfg.hemiIntensity;
  }
  if (refs.key) {
    refs.key.color.setHex(cfg.keyColor);
    refs.key.intensity = cfg.keyIntensity;
    refs.key.position.set(...cfg.keyPosition);
  }
  if (refs.fill) {
    refs.fill.color.setHex(cfg.fillColor);
    refs.fill.intensity = cfg.fillIntensity;
    refs.fill.position.set(...cfg.fillPosition);
  }
  if (refs.rim) {
    refs.rim.color.setHex(cfg.rimColor);
    refs.rim.intensity = cfg.rimIntensity;
    refs.rim.position.set(...cfg.rimPosition);
  }
  if (refs.counterRim) {
    refs.counterRim.color.setHex(cfg.counterRimColor);
    refs.counterRim.intensity = cfg.counterRimIntensity;
    refs.counterRim.position.set(...cfg.counterRimPosition);
  }
  if (refs.stageMaterial) {
    refs.stageMaterial.color.setHex(cfg.stageColor);
    refs.stageMaterial.roughness = cfg.stageRoughness;
    refs.stageMaterial.metalness = cfg.stageMetalness;
    refs.stageMaterial.needsUpdate = true;
  }
  if (refs.scene && "environmentIntensity" in refs.scene) {
    refs.scene.environmentIntensity = cfg.environmentIntensity;
  }
  if (refs.renderer) {
    refs.renderer.toneMappingExposure = cfg.exposure;
  }

  return cfg;
}
