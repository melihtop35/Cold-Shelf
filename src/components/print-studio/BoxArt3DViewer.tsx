import {
  Camera,
  CheckCircle2,
  Disc3,
  ExternalLink,
  FlipHorizontal2,
  FolderOpen,
  Layers,
  RotateCcw,
  RotateCw,
  Sun,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import {
  buildBoxArtScene,
  buildPrintableCase,
  saveStudioSnapshotPng,
  type BoxArtDesign,
  type QrMatrixDto,
  type StudioSnapshotResult,
} from "../../types/ipc";
import {
  loadHtmlImage,
  rasterizeScenePanelToCanvas,
  type NaturalSizeMap,
  type SlotUrlMap,
} from "./boxArtTextureRenderer";
import {
  applyLightingPresetToScene,
  LIGHTING_PRESETS,
  type LightingPresetId,
} from "./lightingPresets";
import {
  buildPhysicalModelForDesign,
  buildPrintableCaseModel,
  type PhysicalModelHandle,
  type PhysicalModelState,
  type PhysicalModelTextures,
} from "./physicalModels3d";

export interface BoxArt3DViewerProps {
  design: BoxArtDesign;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  backBgUrl?: string | null;
  spineUrl?: string | null;
  discUrl?: string | null;
  screenshotUrls?: Array<string | null>;
  qrMatrix: QrMatrixDto | null;
  outputDir?: string;
  onOpenPath?: (path: string) => void;
  onRevealFolder?: (path: string) => void;
}

type CameraAnglePreset = "hero" | "front" | "spine" | "back" | "top";

const LIGHTING_PRESET_IDS: readonly LightingPresetId[] = [
  "studio",
  "warm_shelf",
  "cold_vault",
];

function canCreateWebGLContext(): boolean {
  if (typeof document === "undefined") return false;
  try {
    const c = document.createElement("canvas");
    const gl = c.getContext("webgl2") || c.getContext("webgl");
    return Boolean(gl);
  } catch {
    return false;
  }
}

function getCameraPresetPosition(preset: CameraAnglePreset): [number, number, number] {
  switch (preset) {
    case "front":
      return [0, 0.1, 5.2];
    case "spine":
      return [-4.8, 0.2, 1.4];
    case "back":
      return [0, 0.1, -5.2];
    case "top":
      return [0, 5.0, 1.2];
    case "hero":
    default:
      return [2.7, 1.15, 4.4];
  }
}

function getCameraTarget(template: BoxArtDesign["template"]): number {
  return template === "papercraft_insert" ? 1.25 : 0;
}

function getTemplateCameraPosition(
  preset: CameraAnglePreset,
  template: BoxArtDesign["template"],
): [number, number, number] {
  const [x, y, z] = getCameraPresetPosition(preset);
  const scale = template === "papercraft_insert" ? 2.8 : 1;
  return [x * scale + getCameraTarget(template), y * scale, z * scale];
}

function createPlaceholderTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 2;
  c.height = 2;
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

export function BoxArt3DViewer({
  design,
  coverUrl,
  heroUrl,
  logoUrl,
  backBgUrl = null,
  spineUrl = null,
  discUrl = null,
  screenshotUrls = [],
  qrMatrix,
  outputDir,
  onOpenPath,
  onRevealFolder,
}: BoxArt3DViewerProps) {
  const { t } = useTranslation();
  const mountRef = useRef<HTMLDivElement | null>(null);
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelHandleRef = useRef<PhysicalModelHandle | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const texturesRef = useRef<PhysicalModelTextures | null>(null);
  const lastGeometryKeyRef = useRef<string | null>(null);
  const dirtyRef = useRef(true);
  const lastSizeRef = useRef<{ w: number; h: number }>({ w: 0, h: 0 });

  const ambientLightRef = useRef<THREE.AmbientLight | null>(null);
  const hemiLightRef = useRef<THREE.HemisphereLight | null>(null);
  const keyLightRef = useRef<THREE.DirectionalLight | null>(null);
  const fillLightRef = useRef<THREE.DirectionalLight | null>(null);
  const rimLightRef = useRef<THREE.PointLight | null>(null);
  const counterRimLightRef = useRef<THREE.PointLight | null>(null);
  const stageMatRef = useRef<THREE.MeshStandardMaterial | null>(null);
  const cameraTweenRef = useRef<THREE.Vector3 | null>(null);

  const [webglSupported] = useState<boolean>(() => canCreateWebGLContext());
  const [openAngleDeg, setOpenAngleDeg] = useState(0);
  const [discPopped, setDiscPopped] = useState(false);
  const [isFlipped, setIsFlipped] = useState(false);
  const [foldProgress, setFoldProgress] = useState(0.35);
  const [appliedStickers, setAppliedStickers] = useState(false);
  const [autoRotate, setAutoRotate] = useState(false);
  const [lightingMood, setLightingMood] = useState<LightingPresetId>("studio");
  const [snapshotBusy, setSnapshotBusy] = useState(false);
  const [snapshotSaved, setSnapshotSaved] = useState<StudioSnapshotResult | null>(null);
  const [snapshotError, setSnapshotError] = useState<string | null>(null);
  const [previewMode, setPreviewMode] = useState<"art" | "print">("art");
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);

  const isCaseOpen = openAngleDeg > 10;

  const stateRef = useRef<PhysicalModelState>({
    openAngleDeg,
    discPopped,
    isFlipped,
    foldProgress,
    appliedStickers,
  });
  stateRef.current = {
    openAngleDeg,
    discPopped,
    isFlipped,
    foldProgress,
    appliedStickers,
  };

  const autoRotateRef = useRef(autoRotate);
  autoRotateRef.current = autoRotate;

  const lightingMoodRef = useRef(lightingMood);
  lightingMoodRef.current = lightingMood;

  const markDirty = useCallback(() => {
    dirtyRef.current = true;
  }, []);

  // Reset contextual toggles only when template changes
  useEffect(() => {
    setOpenAngleDeg(0);
    setDiscPopped(false);
    setIsFlipped(false);
    setFoldProgress(0.35);
    setAppliedStickers(false);
    dirtyRef.current = true;
  }, [design.template]);

  // Mark scene dirty whenever interactive 3D control state changes
  useEffect(() => {
    dirtyRef.current = true;
  }, [openAngleDeg, discPopped, isFlipped, foldProgress, appliedStickers, autoRotate]);

  // Initialize Three.js WebGL scene once
  useEffect(() => {
    if (!webglSupported) return;
    const container = mountRef.current;
    if (!container) return;

    const width = Math.max(320, container.clientWidth || 640);
    const height = Math.max(320, container.clientHeight || 460);
    lastSizeRef.current = { w: width, h: height };

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: true,
      preserveDrawingBuffer: true,
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(width, height);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    rendererRef.current = renderer;

    container.innerHTML = "";
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    sceneRef.current = scene;

    const pmrem = new THREE.PMREMGenerator(renderer);
    const envTex = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environment = envTex;

    const camera = new THREE.PerspectiveCamera(36, width / height, 0.1, 60);
    const [cx, cy, cz] = getCameraPresetPosition("hero");
    camera.position.set(cx, cy, cz);
    cameraRef.current = camera;

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.minDistance = 2.0;
    controls.maxDistance = 18.0;
    controls.target.set(0, 0, 0);
    controlsRef.current = controls;

    const onControlsStart = () => {
      cameraTweenRef.current = null;
      dirtyRef.current = true;
    };
    const onControlsChange = () => {
      dirtyRef.current = true;
    };
    controls.addEventListener("start", onControlsStart);
    controls.addEventListener("change", onControlsChange);

    const ambient = new THREE.AmbientLight(0xffffff, 0.42);
    scene.add(ambient);
    ambientLightRef.current = ambient;

    const hemi = new THREE.HemisphereLight(0xf8fafc, 0x1e293b, 0.55);
    scene.add(hemi);
    hemiLightRef.current = hemi;

    const keyLight = new THREE.DirectionalLight(0xffffff, 1.75);
    scene.add(keyLight);
    keyLightRef.current = keyLight;

    const fillLight = new THREE.DirectionalLight(0xdbeafe, 0.72);
    scene.add(fillLight);
    fillLightRef.current = fillLight;

    const rimLight = new THREE.PointLight(0xe2e8f0, 2.1, 22);
    scene.add(rimLight);
    rimLightRef.current = rimLight;

    const counterRimLight = new THREE.PointLight(0xfef3c7, 0.9, 22);
    scene.add(counterRimLight);
    counterRimLightRef.current = counterRimLight;

    const stageGeo = new THREE.CircleGeometry(2.75, 48);
    const stageMat = new THREE.MeshStandardMaterial({
      color: 0x11141c,
      roughness: 0.58,
      metalness: 0.22,
    });
    stageMatRef.current = stageMat;
    const stage = new THREE.Mesh(stageGeo, stageMat);
    stage.rotation.x = -Math.PI * 0.5;
    stage.position.y = -2.15;
    scene.add(stage);

    applyLightingPresetToScene(lightingMoodRef.current, {
      scene,
      renderer,
      ambient,
      hemisphere: hemi,
      key: keyLight,
      fill: fillLight,
      rim: rimLight,
      counterRim: counterRimLight,
      stageMaterial: stageMat,
    });

    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const nw = Math.max(240, Math.round(entry.contentRect.width));
      const nh = Math.max(240, Math.round(entry.contentRect.height));
      if (nw === lastSizeRef.current.w && nh === lastSizeRef.current.h) return;
      lastSizeRef.current = { w: nw, h: nh };
      camera.aspect = nw / nh;
      camera.updateProjectionMatrix();
      renderer.setSize(nw, nh);
      dirtyRef.current = true;
    });
    ro.observe(container);

    let rafId = 0;
    let lastTime = performance.now();
    const prevCamPos = camera.position.clone();
    const prevCamQuat = camera.quaternion.clone();

    const animate = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;

      let tweenMoving = false;
      if (cameraTweenRef.current) {
        tweenMoving = true;
        camera.position.lerp(cameraTweenRef.current, Math.min(1, dt * 7));
        if (camera.position.distanceTo(cameraTweenRef.current) < 0.015) {
          camera.position.copy(cameraTweenRef.current);
          cameraTweenRef.current = null;
          tweenMoving = false;
        }
      }

      controls.autoRotate = autoRotateRef.current;
      controls.autoRotateSpeed = 1.6;
      controls.update();

      const camChanged =
        prevCamPos.distanceToSquared(camera.position) > 1e-8 ||
        Math.abs(1 - Math.abs(prevCamQuat.dot(camera.quaternion))) > 1e-8;
      if (camChanged) {
        prevCamPos.copy(camera.position);
        prevCamQuat.copy(camera.quaternion);
      }

      const animMoving = modelHandleRef.current?.updateAnimation(dt, stateRef.current) ?? false;
      if (dirtyRef.current || tweenMoving || camChanged || autoRotateRef.current || animMoving) {
        renderer.render(scene, camera);
        dirtyRef.current = false;
      }

      rafId = window.requestAnimationFrame(animate);
    };
    rafId = window.requestAnimationFrame(animate);

    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
      controls.removeEventListener("start", onControlsStart);
      controls.removeEventListener("change", onControlsChange);
      controls.dispose();
      modelHandleRef.current?.dispose();
      modelHandleRef.current = null;
      lastGeometryKeyRef.current = null;
      if (texturesRef.current) {
        Object.values(texturesRef.current).forEach((tex) => tex.dispose());
        texturesRef.current = null;
      }
      stageGeo.dispose();
      stageMat.dispose();
      envTex.dispose();
      pmrem.dispose();
      renderer.dispose();
      rendererRef.current = null;
    };
  }, [webglSupported]);

  // Apply lighting mood changes live to every scene light, environment, and exposure
  useEffect(() => {
    applyLightingPresetToScene(lightingMood, {
      scene: sceneRef.current,
      renderer: rendererRef.current,
      ambient: ambientLightRef.current,
      hemisphere: hemiLightRef.current,
      key: keyLightRef.current,
      fill: fillLightRef.current,
      rim: rimLightRef.current,
      counterRim: counterRimLightRef.current,
      stageMaterial: stageMatRef.current,
    });
    dirtyRef.current = true;
  }, [lightingMood]);

  useEffect(() => {
    if (!webglSupported) return;
    const [x, y, z] = getTemplateCameraPosition("hero", design.template);
    controlsRef.current?.target.set(getCameraTarget(design.template), 0, 0);
    cameraTweenRef.current = new THREE.Vector3(x, y, z);
    dirtyRef.current = true;
  }, [design.template, webglSupported]);

  // Stabilize individual screenshot URLs so parent re-renders with new array instances do not thrash 3D state
  const ss0Url = screenshotUrls[0] ?? null;
  const ss1Url = screenshotUrls[1] ?? null;
  const ss2Url = screenshotUrls[2] ?? null;

  const geometryKey = useMemo(
    () =>
      JSON.stringify({
        template: design.template,
        mediaHolder: design.mediaHolder,
        microSdBackupSlot: design.microSdBackupSlot,
        cardstockThicknessMm: design.cardstockThicknessMm,
        usbCradle: design.usbCradle,
        casePlasticColor: design.casePlasticColor,
        finishStyle: design.finishStyle,
        surfaceAlt: design.palette.surfaceAlt,
        accent: design.palette.accent,
        previewMode,
      }),
    [
      design.template,
      design.mediaHolder,
      design.microSdBackupSlot,
      design.cardstockThicknessMm,
      design.usbCradle,
      design.casePlasticColor,
      design.finishStyle,
      design.palette.surfaceAlt,
      design.palette.accent,
      previewMode,
    ],
  );

  // Swap textures in-place for artwork/text/transform edits, and rebuild 3D geometry only on structural changes
  useEffect(() => {
    if (!webglSupported) return;
    const scene = sceneRef.current;
    if (!scene) return;

    let cancelled = false;
    const needsGeometryRebuild =
      !modelHandleRef.current || lastGeometryKeyRef.current !== geometryKey;
    if (needsGeometryRebuild) setPreviewLoading(true);
    const delayMs = needsGeometryRebuild ? 0 : 45;

    const timer = window.setTimeout(() => {
      void (async () => {
        const loadedImgs = await Promise.all([
          loadHtmlImage(coverUrl),
          loadHtmlImage(heroUrl),
          loadHtmlImage(logoUrl),
          loadHtmlImage(backBgUrl),
          loadHtmlImage(spineUrl),
          loadHtmlImage(discUrl),
          loadHtmlImage(ss0Url),
          loadHtmlImage(ss1Url),
          loadHtmlImage(ss2Url),
        ]);
        if (cancelled) return;

        const [coverImg, heroImg, logoImg, backBgImg, spineImg, discImg, s0Img, s1Img, s2Img] =
          loadedImgs;
        const slotUrls: SlotUrlMap = {
          cover: coverUrl,
          hero: heroUrl,
          logo: logoUrl,
          back_bg: backBgUrl,
          spine: spineUrl,
          disc: discUrl,
          screenshot_0: ss0Url,
          screenshot_1: ss1Url,
          screenshot_2: ss2Url,
        };
        const naturalSizes: NaturalSizeMap = {};
        const urlPairs: Array<[string | null, HTMLImageElement | null]> = [
          [coverUrl, coverImg],
          [heroUrl, heroImg],
          [logoUrl, logoImg],
          [backBgUrl, backBgImg],
          [spineUrl, spineImg],
          [discUrl, discImg],
          [ss0Url, s0Img],
          [ss1Url, s1Img],
          [ss2Url, s2Img],
        ];
        for (const [u, img] of urlPairs) {
          if (u && img) {
            const nw = img.naturalWidth || img.width;
            const nh = img.naturalHeight || img.height;
            if (nw > 0 && nh > 0) {
              naturalSizes[u] = { w: nw, h: nh };
            }
          }
        }

        const sceneOpts = {
          includePrintMarks: false,
          targetDiscOnly: false,
          hasCoverImage: Boolean(coverUrl),
          hasHeroImage: Boolean(heroUrl),
          hasLogoImage: Boolean(logoUrl),
          hasBackBgImage: Boolean(backBgUrl),
          hasSpineImage: Boolean(spineUrl),
          hasDiscImage: Boolean(discUrl),
          screenshotPresence: [Boolean(ss0Url), Boolean(ss1Url), Boolean(ss2Url)],
        };

        const [caseScene, discScene] = await Promise.all([
          buildBoxArtScene(design, false, sceneOpts),
          buildBoxArtScene(design, false, { ...sceneOpts, targetDiscOnly: true }),
        ]);
        if (cancelled) return;

        const [frontC, backC, spineC, discC, trayC, stickerC] = await Promise.all([
          rasterizeScenePanelToCanvas(caseScene, "front", slotUrls, naturalSizes, 1024),
          rasterizeScenePanelToCanvas(caseScene, "back", slotUrls, naturalSizes, 1024),
          design.template !== "game_card" && design.template !== "sticker_sheet"
            ? rasterizeScenePanelToCanvas(caseScene, "spine", slotUrls, naturalSizes, 256)
            : Promise.resolve(null),
          rasterizeScenePanelToCanvas(discScene, "disc", slotUrls, naturalSizes, 1024),
          design.template === "papercraft_insert"
            ? rasterizeScenePanelToCanvas(caseScene, "tray", slotUrls, naturalSizes, 1024)
            : Promise.resolve(null),
          design.template === "sticker_sheet"
            ? rasterizeScenePanelToCanvas(caseScene, "sticker_sheet", slotUrls, naturalSizes, 1024)
            : Promise.resolve(null),
        ]);
        if (cancelled) return;

        const makeTex = (canvas: HTMLCanvasElement) => {
          const tex = new THREE.CanvasTexture(canvas);
          tex.colorSpace = THREE.SRGBColorSpace;
          tex.anisotropy = 4;
          tex.needsUpdate = true;
          return tex;
        };

        const nextTextures: PhysicalModelTextures = {
          front: makeTex(frontC),
          back: makeTex(backC),
          spine: spineC ? makeTex(spineC) : createPlaceholderTexture(),
          disc: makeTex(discC),
          tray: trayC ? makeTex(trayC) : createPlaceholderTexture(),
          stickerSheet: stickerC ? makeTex(stickerC) : createPlaceholderTexture(),
        };

        const prevTextures = texturesRef.current;
        if (modelHandleRef.current && lastGeometryKeyRef.current === geometryKey) {
          modelHandleRef.current.updateTextures(nextTextures);
          texturesRef.current = nextTextures;
        } else {
          const isPhysicalCase = design.template === "bluray_case" ||
            design.template === "dvd_case" || design.template === "cd_jewel";
          let printable;
          try {
            printable = isPhysicalCase ? await buildPrintableCase(design) : null;
          } catch (error) {
            Object.values(nextTextures).forEach((tex) => tex.dispose());
            throw error;
          }
          if (cancelled) {
            Object.values(nextTextures).forEach((tex) => tex.dispose());
            return;
          }
          if (modelHandleRef.current) {
            scene.remove(modelHandleRef.current.group);
            modelHandleRef.current.dispose();
          }
          const handle = printable
            ? buildPrintableCaseModel(design, printable, nextTextures, previewMode === "art", stateRef.current)
            : buildPhysicalModelForDesign(design, nextTextures, stateRef.current);
          texturesRef.current = nextTextures;
          modelHandleRef.current = handle;
          lastGeometryKeyRef.current = geometryKey;
          scene.add(handle.group);
        }

        if (prevTextures) {
          Object.values(prevTextures).forEach((tex) => tex.dispose());
        }
        setPreviewError(null);
        setPreviewLoading(false);
        markDirty();
      })().catch((err: unknown) => {
        if (!cancelled) {
          setPreviewError(err instanceof Error ? err.message : String(err));
          setPreviewLoading(false);
        }
      });
    }, delayMs);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [
    webglSupported,
    geometryKey,
    previewMode,
    design,
    coverUrl,
    heroUrl,
    logoUrl,
    backBgUrl,
    spineUrl,
    discUrl,
    ss0Url,
    ss1Url,
    ss2Url,
    qrMatrix,
    t,
    markDirty,
  ]);

  function handleCameraPreset(preset: CameraAnglePreset) {
    const [x, y, z] = getTemplateCameraPosition(preset, design.template);
    cameraTweenRef.current = new THREE.Vector3(x, y, z);
    controlsRef.current?.target.set(getCameraTarget(design.template), 0, 0);
    dirtyRef.current = true;
  }

  async function handleSaveSnapshot() {
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    const camera = cameraRef.current;
    if (!renderer || !scene || !camera) return;

    setSnapshotBusy(true);
    setSnapshotError(null);
    try {
      const sizeVec = new THREE.Vector2();
      renderer.getSize(sizeVec);
      const prevPixelRatio = renderer.getPixelRatio();
      const prevBg = scene.background;

      // Render high-resolution opaque frame synchronously right before toDataURL
      const cfg = LIGHTING_PRESETS[lightingMood];
      scene.background = new THREE.Color(cfg.bgHex);
      renderer.setPixelRatio(2);
      renderer.render(scene, camera);
      const dataUrl = renderer.domElement.toDataURL("image/png");

      scene.background = prevBg;
      renderer.setPixelRatio(prevPixelRatio);
      renderer.setSize(sizeVec.x, sizeVec.y);
      renderer.render(scene, camera);

      const safeTitle = design.title.replace(/[^a-z0-9-_]+/gi, "_") || "ColdShelf";
      const fileName = `${design.catalogNumber.replace(/[^0-9]/g, "") || "000"}_${safeTitle}_${design.template}_3D.png`;
      const saved = await saveStudioSnapshotPng(fileName, dataUrl, outputDir || null);
      setSnapshotSaved(saved);
    } catch (err) {
      setSnapshotError(err instanceof Error ? err.message : String(err));
    } finally {
      setSnapshotBusy(false);
    }
  }

  const isCaseTemplate =
    design.template === "bluray_case" ||
    design.template === "dvd_case" ||
    design.template === "cd_jewel";

  const activePresetCfg = LIGHTING_PRESETS[lightingMood];

  return (
    <div className="flex w-full flex-col gap-3">
      {/* Contextual 3D Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-white/10 bg-[#0D0F14] px-3 py-2">
        {isCaseTemplate && (
          <div role="group" aria-label={t("views.print.viewer3d.previewMode")}>
            {(["art", "print"] as const).map((mode) => (
              <button key={mode} type="button" aria-pressed={previewMode === mode}
                onClick={() => setPreviewMode(mode)}
                className={`rounded-sm border px-2 py-1 text-[11px] ${previewMode === mode ? "border-amber-400 text-amber-300" : "border-white/10 text-zinc-300"}`}>
                {t(`views.print.viewer3d.preview.${mode}`)}
              </button>
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-1">
          {(["hero", "front", "spine", "back", "top"] as const).map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => handleCameraPreset(preset)}
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 font-mono text-[10px] text-zinc-300 hover:border-amber-400 hover:text-white"
            >
              {t(`views.print.viewer3d.angles.${preset}`)}
            </button>
          ))}
        </div>

        {isCaseTemplate && <p className="text-xs text-zinc-400">{t(`views.print.viewer3d.previewHint.${previewMode}`)}</p>}
        {previewError && <p role="alert" className="text-xs text-rose-400">{previewError}</p>}
        <div className="flex flex-wrap items-center gap-1.5">
          {isCaseTemplate && previewMode === "art" && (
            <>
              <button
                type="button"
                onClick={() => setOpenAngleDeg((deg) => (deg > 10 ? 0 : 110))}
                className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold ${
                  isCaseOpen
                    ? "border-amber-400 bg-amber-500 text-zinc-950"
                    : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-amber-400"
                }`}
              >
                <FolderOpen className="h-3 w-3" aria-hidden="true" />
                {isCaseOpen
                  ? t("views.print.viewer3d.closeCase")
                  : t("views.print.viewer3d.openCase")}
              </button>
              <label className="inline-flex items-center gap-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-200">
                <span>{t("views.print.viewer3d.openAngleLabel")}</span>
                <input
                  type="range"
                  aria-label={t("views.print.viewer3d.openAngleLabel")}
                  min={0}
                  max={180}
                  value={openAngleDeg}
                  onChange={(e) => setOpenAngleDeg(Number(e.target.value))}
                  className="w-16 accent-amber-500"
                />
                <span className="w-7 text-right font-mono text-amber-300">
                  {openAngleDeg}°
                </span>
              </label>
              <button
                type="button"
                disabled={!isCaseOpen}
                onClick={() => setDiscPopped((v) => !v)}
                className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold disabled:opacity-40 ${
                  discPopped
                    ? "border-emerald-400 bg-emerald-500 text-zinc-950"
                    : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-emerald-400"
                }`}
              >
                <Disc3 className="h-3 w-3" aria-hidden="true" />
                {design.mediaHolder === "optical_disc"
                  ? t("views.print.viewer3d.popDisc")
                  : t("views.print.viewer3d.popMedia")}
              </button>
            </>
          )}

          {design.template === "game_card" && (
            <button
              type="button"
              onClick={() => setIsFlipped((v) => !v)}
              className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold ${
                isFlipped
                  ? "border-amber-400 bg-amber-500 text-zinc-950"
                  : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-amber-400"
              }`}
            >
              <FlipHorizontal2 className="h-3 w-3" aria-hidden="true" />
              {t("views.print.viewer3d.flipCard")}
            </button>
          )}

          {design.template === "papercraft_insert" && (
            <label className="inline-flex items-center gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2.5 py-1 text-[11px] text-zinc-200">
              <span>{t("views.print.viewer3d.foldAngle")}</span>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round(foldProgress * 100)}
                onChange={(e) => setFoldProgress(Number(e.target.value) / 100)}
                className="w-24 accent-amber-500"
              />
              <span className="w-8 text-right font-mono text-amber-300">
                {Math.round(foldProgress * 100)}%
              </span>
            </label>
          )}

          {design.template === "sticker_sheet" && (
            <button
              type="button"
              onClick={() => setAppliedStickers((v) => !v)}
              className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold ${
                appliedStickers
                  ? "border-emerald-400 bg-emerald-500 text-zinc-950"
                  : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-emerald-400"
              }`}
            >
              <Layers className="h-3 w-3" aria-hidden="true" />
              {appliedStickers
                ? t("views.print.viewer3d.sheetView")
                : t("views.print.viewer3d.appliedOnMedia")}
            </button>
          )}

          <button
            type="button"
            onClick={() => setAutoRotate((v) => !v)}
            className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
              autoRotate
                ? "border-amber-400/60 bg-amber-500/20 text-amber-300"
                : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-400 hover:text-white"
            }`}
          >
            <RotateCw className="h-3 w-3" aria-hidden="true" />
            {t("views.print.viewer3d.autoRotate")}
          </button>

          {/* Direct Selectable Lighting Presets */}
          <div
            role="group"
            aria-label={t("views.print.viewer3d.lightingGroupLabel")}
            className="inline-flex items-center rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5"
          >
            <Sun className="mx-1 h-3 w-3 text-amber-400" aria-hidden="true" />
            {LIGHTING_PRESET_IDS.map((presetId) => (
              <button
                key={presetId}
                type="button"
                aria-pressed={lightingMood === presetId}
                onClick={() => setLightingMood(presetId)}
                className={`rounded-sm px-2 py-0.5 text-[10px] font-medium transition-colors ${
                  lightingMood === presetId
                    ? "bg-amber-500 font-bold text-zinc-950"
                    : "text-zinc-300 hover:text-white"
                }`}
              >
                {t(`views.print.viewer3d.lighting.${presetId}`)}
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={() => handleCameraPreset("hero")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
            title={t("views.print.viewer3d.resetCamera")}
          >
            <RotateCcw className="h-3 w-3" aria-hidden="true" />
          </button>

          <button
            type="button"
            disabled={!webglSupported || snapshotBusy}
            onClick={() => void handleSaveSnapshot()}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-300 hover:border-emerald-400 hover:text-white disabled:opacity-40"
          >
            <Camera className="h-3 w-3 text-emerald-400" aria-hidden="true" />
            {t("views.print.viewer3d.snapshot")}
          </button>
        </div>
      </div>

      {/* 3D WebGL Stage */}
      {webglSupported ? (
        <div
          ref={mountRef}
          data-testid="threejs-3d-stage"
          className="relative h-[460px] w-full cursor-grab overflow-hidden rounded-sm border border-white/10 active:cursor-grabbing"
          style={{ background: activePresetCfg.stageCssBackground, visibility: previewError || previewLoading ? "hidden" : "visible" }}
        />
      ) : (
        <div
          data-testid="threejs-3d-fallback"
          className="flex h-[400px] w-full flex-col items-center justify-center gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-6 text-center"
        >
          <p className="text-sm font-bold text-white">{design.title}</p>
          <p className="font-mono text-xs text-amber-400">
            {t(`views.print.templates.${design.template}`)}
          </p>
          <p className="max-w-md text-xs text-zinc-400">
            {t("views.print.viewer3d.webglUnavailable")}
          </p>
        </div>
      )}

      {snapshotSaved && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-300">
          <span className="inline-flex items-center gap-1.5 font-mono">
            <CheckCircle2 className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            {t("views.print.viewer3d.snapshotSavedToast", {
              path: snapshotSaved.outputPngPath,
            })}
          </span>
          <div className="flex items-center gap-1.5">
            {onOpenPath && (
              <button
                type="button"
                onClick={() => onOpenPath(snapshotSaved.outputPngPath)}
                className="inline-flex items-center gap-1 rounded-sm bg-emerald-500 px-2.5 py-1 text-[11px] font-bold text-zinc-950 hover:bg-emerald-400"
              >
                <ExternalLink className="h-3 w-3" aria-hidden="true" />
                {t("views.print.viewer3d.openImage")}
              </button>
            )}
            {onRevealFolder && (
              <button
                type="button"
                onClick={() => onRevealFolder(snapshotSaved.outputPngPath)}
                className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-2.5 py-1 text-[11px] font-semibold text-emerald-200 hover:bg-emerald-500/20"
              >
                <FolderOpen className="h-3 w-3" aria-hidden="true" />
                {t("views.print.actions.showInFolder")}
              </button>
            )}
          </div>
        </div>
      )}

      {snapshotError && (
        <p className="text-xs text-rose-400">
          {t("common.errorPrefix")}: {snapshotError}
        </p>
      )}

      <p className="text-center font-mono text-[10px] text-zinc-500">
        {t("views.print.viewer3d.orbitHint")}
      </p>
    </div>
  );
}
