import {
  Camera,
  Disc3,
  FlipHorizontal2,
  FolderOpen,
  Layers,
  RotateCcw,
  RotateCw,
  Sun,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import type { BoxArtDesign, QrMatrixDto } from "../../types/ipc";
import {
  loadHtmlImage,
  renderBackCanvas,
  renderDiscCanvas,
  renderFrontCanvas,
  renderPapercraftTrayCanvas,
  renderSpineCanvas,
  renderStickerSheetCanvas,
  type LoadedSlotImages,
} from "./boxArtTextureRenderer";
import {
  buildPhysicalModelForDesign,
  type PhysicalModelHandle,
  type PhysicalModelState,
  type PhysicalModelTextures,
} from "./physicalModels3d";
import { getTemplateGeometry } from "./templates";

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
}

type CameraAnglePreset = "hero" | "front" | "spine" | "back" | "top";
type LightingMood = "studio" | "warm" | "vault";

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
}: BoxArt3DViewerProps) {
  const { t } = useTranslation();
  const mountRef = useRef<HTMLDivElement | null>(null);
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelHandleRef = useRef<PhysicalModelHandle | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const texturesRef = useRef<PhysicalModelTextures | null>(null);
  const keyLightRef = useRef<THREE.DirectionalLight | null>(null);
  const rimLightRef = useRef<THREE.PointLight | null>(null);
  const cameraTweenRef = useRef<THREE.Vector3 | null>(null);

  const [webglSupported] = useState<boolean>(() => canCreateWebGLContext());
  const [isOpen, setIsOpen] = useState(false);
  const [discPopped, setDiscPopped] = useState(false);
  const [isFlipped, setIsFlipped] = useState(false);
  const [foldProgress, setFoldProgress] = useState(0.35);
  const [appliedStickers, setAppliedStickers] = useState(false);
  const [autoRotate, setAutoRotate] = useState(false);
  const [lightingMood, setLightingMood] = useState<LightingMood>("studio");

  const stateRef = useRef<PhysicalModelState>({
    isOpen,
    discPopped,
    isFlipped,
    foldProgress,
    appliedStickers,
  });
  stateRef.current = { isOpen, discPopped, isFlipped, foldProgress, appliedStickers };

  const autoRotateRef = useRef(autoRotate);
  autoRotateRef.current = autoRotate;

  // Reset contextual toggles when switching template
  useEffect(() => {
    setIsOpen(false);
    setDiscPopped(false);
    setIsFlipped(false);
    setFoldProgress(0.35);
    setAppliedStickers(false);
  }, [design.template]);

  // Initialize Three.js WebGL scene once
  useEffect(() => {
    if (!webglSupported) return;
    const container = mountRef.current;
    if (!container) return;

    const width = Math.max(320, container.clientWidth || 640);
    const height = Math.max(320, container.clientHeight || 460);

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: true,
      preserveDrawingBuffer: true,
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(width, height);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.1;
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
    controls.maxDistance = 12.0;
    controls.target.set(0, 0, 0);
    controlsRef.current = controls;

    const ambient = new THREE.AmbientLight(0xffffff, 0.45);
    scene.add(ambient);

    const keyLight = new THREE.DirectionalLight(0xffffff, 1.45);
    keyLight.position.set(4, 6, 5);
    scene.add(keyLight);
    keyLightRef.current = keyLight;

    const rimLight = new THREE.PointLight(0xf59e0b, 1.8, 18);
    rimLight.position.set(-4, 2.5, -3.5);
    scene.add(rimLight);
    rimLightRef.current = rimLight;

    // Subtle reflective pedestal disc under the physical object
    const stageGeo = new THREE.CircleGeometry(2.6, 48);
    const stageMat = new THREE.MeshStandardMaterial({
      color: 0x0b0d12,
      roughness: 0.72,
      metalness: 0.18,
    });
    const stage = new THREE.Mesh(stageGeo, stageMat);
    stage.rotation.x = -Math.PI * 0.5;
    stage.position.y = -2.15;
    scene.add(stage);

    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const nw = Math.max(240, Math.round(entry.contentRect.width));
      const nh = Math.max(240, Math.round(entry.contentRect.height));
      camera.aspect = nw / nh;
      camera.updateProjectionMatrix();
      renderer.setSize(nw, nh);
    });
    ro.observe(container);

    let rafId = 0;
    let lastTime = performance.now();
    const animate = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;

      if (cameraTweenRef.current) {
        camera.position.lerp(cameraTweenRef.current, Math.min(1, dt * 7));
        if (camera.position.distanceTo(cameraTweenRef.current) < 0.02) {
          camera.position.copy(cameraTweenRef.current);
          cameraTweenRef.current = null;
        }
      }

      controls.autoRotate = autoRotateRef.current;
      controls.autoRotateSpeed = 1.6;
      controls.update();

      modelHandleRef.current?.updateAnimation(dt, stateRef.current);
      renderer.render(scene, camera);
      rafId = window.requestAnimationFrame(animate);
    };
    rafId = window.requestAnimationFrame(animate);

    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
      controls.dispose();
      modelHandleRef.current?.dispose();
      modelHandleRef.current = null;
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

  // Apply lighting mood changes
  useEffect(() => {
    const key = keyLightRef.current;
    const rim = rimLightRef.current;
    if (!key || !rim) return;
    if (lightingMood === "warm") {
      key.color.setHex(0xfff1d6);
      key.intensity = 1.55;
      rim.color.setHex(0xf59e0b);
      rim.intensity = 2.4;
    } else if (lightingMood === "vault") {
      key.color.setHex(0xdbeafe);
      key.intensity = 1.2;
      rim.color.setHex(0x10b981);
      rim.intensity = 2.8;
    } else {
      key.color.setHex(0xffffff);
      key.intensity = 1.45;
      rim.color.setHex(0xf59e0b);
      rim.intensity = 1.6;
    }
  }, [lightingMood]);

  // Rebuild physical 3D mesh & textures whenever design/images change
  useEffect(() => {
    if (!webglSupported) return;
    const scene = sceneRef.current;
    if (!scene) return;

    let cancelled = false;
    void (async () => {
      const [cover, hero, logo, backBg, spine, disc, ...shots] = await Promise.all([
        loadHtmlImage(coverUrl),
        loadHtmlImage(heroUrl),
        loadHtmlImage(logoUrl),
        loadHtmlImage(backBgUrl),
        loadHtmlImage(spineUrl),
        loadHtmlImage(discUrl),
        ...screenshotUrls.slice(0, 3).map((u) => loadHtmlImage(u)),
      ]);
      if (cancelled) return;

      const loaded: LoadedSlotImages = {
        cover,
        hero,
        logo,
        backBg,
        spine,
        disc,
        screenshots: shots,
      };

      const geom = getTemplateGeometry(design.template);
      const makeTex = (canvas: HTMLCanvasElement) => {
        const tex = new THREE.CanvasTexture(canvas);
        tex.colorSpace = THREE.SRGBColorSpace;
        tex.anisotropy = 4;
        tex.needsUpdate = true;
        return tex;
      };

      const frontW = design.template === "cd_jewel" ? 120 : geom.frontWidthMm;
      const frontH = design.template === "cd_jewel" ? 120 : geom.trimHeightMm;
      const backW = design.template === "cd_jewel" ? 137 : geom.backWidthMm;
      const backH = design.template === "cd_jewel" ? 118 : geom.trimHeightMm;
      const spineW = Math.max(6.5, geom.spineWidthMm || 14);

      const textures: PhysicalModelTextures = {
        front: makeTex(renderFrontCanvas(design, loaded, t, frontW, frontH)),
        back: makeTex(renderBackCanvas(design, loaded, qrMatrix, t, backW, backH)),
        spine: makeTex(renderSpineCanvas(design, loaded, t, spineW, backH)),
        disc: makeTex(renderDiscCanvas(design, loaded, t)),
        tray: makeTex(renderPapercraftTrayCanvas(design, t)),
        stickerSheet: makeTex(renderStickerSheetCanvas(design, qrMatrix, t, loaded.cover)),
      };

      if (modelHandleRef.current) {
        scene.remove(modelHandleRef.current.group);
        modelHandleRef.current.dispose();
      }
      if (texturesRef.current) {
        Object.values(texturesRef.current).forEach((tex) => tex.dispose());
      }

      const handle = buildPhysicalModelForDesign(design, textures);
      texturesRef.current = textures;
      modelHandleRef.current = handle;
      scene.add(handle.group);
    })();

    return () => {
      cancelled = true;
    };
  }, [
    webglSupported,
    design,
    coverUrl,
    heroUrl,
    logoUrl,
    backBgUrl,
    spineUrl,
    discUrl,
    screenshotUrls,
    qrMatrix,
    t,
  ]);

  function handleCameraPreset(preset: CameraAnglePreset) {
    const [x, y, z] = getCameraPresetPosition(preset);
    cameraTweenRef.current = new THREE.Vector3(x, y, z);
    controlsRef.current?.target.set(0, 0, 0);
  }

  function handleSaveSnapshot() {
    const renderer = rendererRef.current;
    if (!renderer) return;
    const url = renderer.domElement.toDataURL("image/png");
    const a = document.createElement("a");
    a.href = url;
    a.download = `${design.title.replace(/[^a-z0-9-_]+/gi, "_")}_3D.png`;
    a.click();
  }

  const isCaseTemplate =
    design.template === "bluray_case" ||
    design.template === "dvd_case" ||
    design.template === "cd_jewel";

  return (
    <div className="flex w-full flex-col gap-3">
      {/* Contextual 3D Controls Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-white/10 bg-[#0D0F14] px-3 py-2">
        <div className="flex flex-wrap items-center gap-1">
          {(["hero", "front", "spine", "back", "top"] as const).map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => handleCameraPreset(preset)}
              className="rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 font-mono text-[10px] text-zinc-300 hover:border-amber-400 hover:text-white"
            >
              {t(`views.print.viewer3d.angles.${preset}`)}
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {isCaseTemplate && (
            <>
              <button
                type="button"
                onClick={() => setIsOpen((v) => !v)}
                className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold ${
                  isOpen
                    ? "border-amber-400 bg-amber-500 text-zinc-950"
                    : "border-white/15 bg-[#181B22] text-zinc-200 hover:border-amber-400"
                }`}
              >
                <FolderOpen className="h-3 w-3" aria-hidden="true" />
                {isOpen
                  ? t("views.print.viewer3d.closeCase")
                  : t("views.print.viewer3d.openCase")}
              </button>
              <button
                type="button"
                disabled={!isOpen}
                onClick={() => setDiscPopped((v) => !v)}
                className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold disabled:opacity-40 ${
                  discPopped
                    ? "border-emerald-400 bg-emerald-500 text-zinc-950"
                    : "border-white/15 bg-[#181B22] text-zinc-200 hover:border-emerald-400"
                }`}
              >
                <Disc3 className="h-3 w-3" aria-hidden="true" />
                {t("views.print.viewer3d.popDisc")}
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
                  : "border-white/15 bg-[#181B22] text-zinc-200 hover:border-amber-400"
              }`}
            >
              <FlipHorizontal2 className="h-3 w-3" aria-hidden="true" />
              {t("views.print.viewer3d.flipCard")}
            </button>
          )}

          {design.template === "papercraft_insert" && (
            <label className="inline-flex items-center gap-2 rounded-sm border border-white/10 bg-[#181B22] px-2.5 py-1 text-[11px] text-zinc-200">
              <span>{t("views.print.viewer3d.foldAngle")}</span>
              <input
                type="range"
                min={0}
                max={100}
                value={Math.round(foldProgress * 100)}
                onChange={(e) => setFoldProgress(Number(e.target.value) / 100)}
                className="w-24 accent-amber-500"
              />
            </label>
          )}

          {design.template === "sticker_sheet" && (
            <button
              type="button"
              onClick={() => setAppliedStickers((v) => !v)}
              className={`inline-flex items-center gap-1 rounded-sm border px-2.5 py-1 text-[11px] font-semibold ${
                appliedStickers
                  ? "border-emerald-400 bg-emerald-500 text-zinc-950"
                  : "border-white/15 bg-[#181B22] text-zinc-200 hover:border-emerald-400"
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
                : "border-white/10 bg-[#181B22] text-zinc-400 hover:text-white"
            }`}
          >
            <RotateCw className="h-3 w-3" aria-hidden="true" />
            {t("views.print.viewer3d.autoRotate")}
          </button>

          <button
            type="button"
            onClick={() =>
              setLightingMood((m) =>
                m === "studio" ? "warm" : m === "warm" ? "vault" : "studio",
              )
            }
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:border-amber-400"
          >
            <Sun className="h-3 w-3 text-amber-400" aria-hidden="true" />
            {t(`views.print.viewer3d.lighting.${lightingMood}`)}
          </button>

          <button
            type="button"
            onClick={() => handleCameraPreset("hero")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
            title={t("views.print.viewer3d.resetCamera")}
          >
            <RotateCcw className="h-3 w-3" aria-hidden="true" />
          </button>

          {webglSupported && (
            <button
              type="button"
              onClick={handleSaveSnapshot}
              className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:border-emerald-400 hover:text-white"
            >
              <Camera className="h-3 w-3 text-emerald-400" aria-hidden="true" />
              {t("views.print.viewer3d.snapshot")}
            </button>
          )}
        </div>
      </div>

      {/* 3D WebGL Stage */}
      {webglSupported ? (
        <div
          ref={mountRef}
          data-testid="threejs-3d-stage"
          className="relative h-[460px] w-full cursor-grab overflow-hidden rounded-sm border border-white/10 bg-[radial-gradient(circle_at_50%_35%,#1a1f2c_0%,#08090d_75%)] active:cursor-grabbing"
        />
      ) : (
        <div
          data-testid="threejs-3d-fallback"
          className="flex h-[400px] w-full flex-col items-center justify-center gap-2 rounded-sm border border-white/10 bg-[#090A0D] p-6 text-center"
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

      <p className="text-center font-mono text-[10px] text-zinc-500">
        {t("views.print.viewer3d.orbitHint")}
      </p>
    </div>
  );
}
