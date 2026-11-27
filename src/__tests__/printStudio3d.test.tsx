import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import * as THREE from "three";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import i18n from "../i18n";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: async () => () => {},
}));

import { BoxArt3DViewer } from "../components/print-studio/BoxArt3DViewer";
import { PrintStudioView } from "../components/print-studio/PrintStudioView";
import {
  computeSlotImageRect,
  serializeSceneToSvgString,
} from "../components/print-studio/boxArtTextureRenderer";
import { SceneSvgRenderer } from "../components/print-studio/canvas/SceneSvgRenderer";
import { applyLightingPresetToScene, LIGHTING_PRESETS } from "../components/print-studio/lightingPresets";
import { buildPhysicalModelForDesign } from "../components/print-studio/physicalModels3d";
import { buildAutoDesign, DEFAULT_IMAGE_TRANSFORM } from "../components/print-studio/templates";
import {
  IpcBridgeUnavailableError,
  saveStudioSnapshotPng,
  type BoxArtScene,
  type UnifiedGameEntry,
} from "../types/ipc";

const SAMPLE_GAME: UnifiedGameEntry = {
  title: "Portal 2",
  store: "steam",
  storeAppId: "620",
  buildVersion: "14289103",
  installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
  installDirName: "Portal 2",
  executableRelPath: "portal2.exe",
  sizeBytes: 11_000_000_000,
  platform: "windows",
  status: { installed: true, archivedOnShelf: false, ownedCloudOnly: false },
  shelfArchives: [],
  installedGame: null,
  metadata: {
    gameKey: "steam:620",
    title: "Portal 2",
    description: "Co-op puzzle benchmark.",
    developer: "Valve",
    publisher: "Valve",
    franchise: "Portal",
    canonicalId: null,
    releaseYear: "2011",
    genres: ["Puzzle"],
    coverPath: null,
    coverAspect: "portrait",
    coverWidth: 600,
    coverHeight: 900,
    heroPath: null,
    logoPath: null,
    iconPath: null,
    galleryAssets: [],
    source: "steam_store",
    matchConfidence: 0.99,
    userLocked: false,
    schemaVersion: 3,
    updatedAt: "2026-11-27T00:00:00Z",
  },
};

describe("Phase 2.14: 3D Lighting, PNG Snapshot, Modular Media Holders & 1:1 STL Export", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("en");
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    mockInvoke.mockReset();
  });

  afterEach(() => {
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    cleanup();
  });

  it("applyLightingPresetToScene produces distinct light colors, intensities, and exposures across Studio, Warm Shelf, and Cold Vault", () => {
    const scene = new THREE.Scene();
    const ambient = new THREE.AmbientLight();
    const hemisphere = new THREE.HemisphereLight();
    const key = new THREE.DirectionalLight();
    const fill = new THREE.DirectionalLight();
    const rim = new THREE.PointLight();
    const counterRim = new THREE.PointLight();
    const stageMaterial = new THREE.MeshStandardMaterial();
    const fakeRenderer = { toneMappingExposure: 1.0 } as unknown as THREE.WebGLRenderer;

    const refs = {
      scene,
      renderer: fakeRenderer,
      ambient,
      hemisphere,
      key,
      fill,
      rim,
      counterRim,
      stageMaterial,
    };

    const studio = applyLightingPresetToScene("studio", refs);
    const studioKeyHex = key.color.getHex();
    expect(key.intensity).toBe(studio.keyIntensity);
    expect(fakeRenderer.toneMappingExposure).toBe(LIGHTING_PRESETS.studio.exposure);

    const warm = applyLightingPresetToScene("warm_shelf", refs);
    const warmKeyHex = key.color.getHex();
    expect(warmKeyHex).not.toBe(studioKeyHex);
    expect(key.intensity).toBe(warm.keyIntensity);
    expect(rim.color.getHex()).toBe(warm.rimColor);
    expect(fakeRenderer.toneMappingExposure).toBe(warm.exposure);

    const vault = applyLightingPresetToScene("cold_vault", refs);
    const vaultKeyHex = key.color.getHex();
    expect(vaultKeyHex).not.toBe(studioKeyHex);
    expect(vaultKeyHex).not.toBe(warmKeyHex);
    expect(rim.color.getHex()).toBe(vault.rimColor);
    expect(counterRim.color.getHex()).toBe(vault.counterRimColor);
    expect(stageMaterial.metalness).toBe(vault.stageMetalness);
  });

  it("BoxArt3DViewer switches lighting presets and supports case open-angle controls", async () => {
    const design = buildAutoDesign(SAMPLE_GAME, "#001", "bluray_case");
    render(
      <BoxArt3DViewer
        design={design}
        coverUrl={null}
        heroUrl={null}
        logoUrl={null}
        qrMatrix={null}
        outputDir="C:\\ColdShelf\\PrintStudio"
        onOpenPath={vi.fn()}
        onRevealFolder={vi.fn()}
      />,
    );

    const studioBtn = screen.getByRole("button", { name: "Studio" });
    const warmBtn = screen.getByRole("button", { name: "Warm Shelf" });
    const vaultBtn = screen.getByRole("button", { name: "Cold Vault" });

    expect(studioBtn.getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(warmBtn);
    expect(warmBtn.getAttribute("aria-pressed")).toBe("true");
    expect(studioBtn.getAttribute("aria-pressed")).toBe("false");

    fireEvent.click(vaultBtn);
    expect(vaultBtn.getAttribute("aria-pressed")).toBe("true");

    const openBtn = screen.getByRole("button", { name: /Open Case/i });
    fireEvent.click(openBtn);
    expect(await screen.findByRole("button", { name: /Close Case/i })).toBeTruthy();

    const angleSlider = screen.getByLabelText(/Open Angle/i) as HTMLInputElement;
    expect(angleSlider.value).toBe("110");
    fireEvent.change(angleSlider, { target: { value: "45" } });
    expect(angleSlider.value).toBe("45");
  });

  it("PrintStudioView updates modular media holder + custom USB dimensions and exports 1:1 STL via IPC", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "list_saved_print_designs_cmd":
          return [];
        case "default_print_output_dir_cmd":
          return "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio";
        case "next_catalog_number_cmd":
          return "#004";
        case "generate_qr_matrix_cmd":
          return { side: 5, modules: Array(25).fill(false) };
        case "export_case_stl_cmd": {
          const req = (args as { request: { design: { mediaHolder: string; usbCradle: { bodyWidthMm: number } }; mode: string } }).request;
          return {
            outputStlPath: "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio\\Models3D\\ColdShelf_004_Bluray_ModularUSB_24x8x45mm.stl",
            template: "bluray_case",
            mode: req.mode,
            mediaHolder: req.design.mediaHolder,
            triangleCount: 2468,
            bytesWritten: 123484,
            bboxWidthMm: 274.0,
            bboxDepthMm: 171.0,
            bboxHeightMm: 7.0,
            minZMm: 0.0,
          };
        }
        default:
          return null;
      }
    });

    render(<PrintStudioView games={[SAMPLE_GAME]} initialGame={SAMPLE_GAME} />);

    // Select Modular USB Cradle and adjust USB Width slider to 24mm
    const modularUsbBtn = await screen.findByRole("button", { name: /Modular USB Cradle/i });
    fireEvent.click(modularUsbBtn);
    expect(modularUsbBtn.getAttribute("aria-pressed")).toBe("true");

    const widthSlider = await screen.findByLabelText(/USB Body Width/i);
    fireEvent.change(widthSlider, { target: { value: "24" } });

    const usbCBtn = screen.getByRole("button", { name: "USB-C" });
    fireEvent.click(usbCBtn);

    // Switch STL mode to Full Printable Case + Tray and click Export 1:1 STL
    const fullCaseBtn = screen.getByRole("button", { name: /Full Printable Case \+ Tray/i });
    fireEvent.click(fullCaseBtn);

    const exportStlBtn = screen.getByRole("button", { name: /Export 1:1 STL/i });
    fireEvent.click(exportStlBtn);

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "export_case_stl_cmd",
        expect.objectContaining({
          request: expect.objectContaining({
            mode: "full_printable_case",
            design: expect.objectContaining({
              mediaHolder: "modular_usb",
              usbCradle: expect.objectContaining({
                connector: "usb_c",
                bodyWidthMm: 24,
              }),
            }),
          }),
        }),
      );
    });

    expect(
      await screen.findByText(/Bounding Box: 274\.0 × 171\.0 × 7\.0 mm · Triangles: 2468/i),
    ).toBeTruthy();

    // Verify all 4 modular media holders switch cleanly
    for (const label of [/Optical Disc Hub/i, /MicroSD Card Bay/i, /Full SD Card Bay/i, /Modular USB Cradle/i]) {
      const btn = screen.getByRole("button", { name: label });
      fireEvent.click(btn);
      expect(btn.getAttribute("aria-pressed")).toBe("true");
    }
  });

  it("saveStudioSnapshotPng invokes save_studio_snapshot_png_cmd with fileName, base64 payload, and outputDir", async () => {
    mockInvoke.mockResolvedValueOnce({
      outputPngPath: "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio\\Snapshots\\004_Portal_2_bluray_case_3D_20261127.png",
      bytesWritten: 4096,
    });

    const result = await saveStudioSnapshotPng(
      "004_Portal_2_bluray_case_3D.png",
      "data:image/png;base64,iVBORw0KGgo=",
      "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio",
    );

    expect(mockInvoke).toHaveBeenCalledWith("save_studio_snapshot_png_cmd", {
      fileName: "004_Portal_2_bluray_case_3D.png",
      pngBase64: "data:image/png;base64,iVBORw0KGgo=",
      outputDir: "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio",
    });
    expect(result.bytesWritten).toBe(4096);
    expect(result.outputPngPath).toContain("Snapshots");
  });

  it("computeSlotImageRect keeps full uncropped image dimensions across Fit (contain) and Fill (cover)", () => {
    const containRect = computeSlotImageRect(1920, 1080, 0, 10, 129.5, 161, {
      ...DEFAULT_IMAGE_TRANSFORM,
      fitMode: "contain",
      zoom: 1,
      offsetX: 0,
      offsetY: 0,
    });
    expect(containRect.drawW).toBeCloseTo(129.5, 2);
    expect(containRect.drawH).toBeCloseTo(129.5 / (16 / 9), 2);
    expect(containRect.drawH).toBeLessThan(161);

    const nudgedContain = computeSlotImageRect(1920, 1080, 0, 10, 129.5, 161, {
      ...DEFAULT_IMAGE_TRANSFORM,
      fitMode: "contain",
      zoom: 1.15,
      offsetX: 12,
      offsetY: -8,
    });
    expect(nudgedContain.drawW).toBeCloseTo(129.5 * 1.15, 2);
    expect(nudgedContain.cx).toBeCloseTo(129.5 * 0.5 + 12, 2);
    expect(nudgedContain.cy).toBeCloseTo(10 + 161 * 0.5 - 8, 2);

    const coverRect = computeSlotImageRect(1920, 1080, 0, 10, 129.5, 161, {
      ...DEFAULT_IMAGE_TRANSFORM,
      fitMode: "cover",
      zoom: 1,
      offsetX: 0,
      offsetY: 0,
    });
    expect(coverRect.drawH).toBeCloseTo(161, 2);
    expect(coverRect.drawW).toBeCloseTo(161 * (16 / 9), 2);
    expect(coverRect.drawW).toBeGreaterThan(129.5);
  });

  it("buildPhysicalModelForDesign preserves initial open angle, settles updateAnimation, and swaps textures in place", () => {
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "bluray_case");
    const makeFakeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const texturesA = {
      front: makeFakeTex(),
      back: makeFakeTex(),
      spine: makeFakeTex(),
      disc: makeFakeTex(),
      tray: makeFakeTex(),
      stickerSheet: makeFakeTex(),
    };
    const initialState = {
      openAngleDeg: 95,
      discPopped: false,
      isFlipped: false,
      foldProgress: 0.7,
      appliedStickers: false,
    };

    const handle = buildPhysicalModelForDesign(design, texturesA, initialState);
    const pivot = handle.group.children.find((c) => Math.abs(c.rotation.y) > 0.1);
    expect(pivot).toBeTruthy();
    expect(pivot!.rotation.y).toBeCloseTo(-(95 * Math.PI) / 180, 4);

    // Already at target angle -> settles immediately and stops requesting renders
    expect(handle.updateAnimation(0.016, initialState)).toBe(false);

    // Swap textures in place without resetting pivot rotation
    const texturesB = {
      front: makeFakeTex(),
      back: makeFakeTex(),
      spine: makeFakeTex(),
      disc: makeFakeTex(),
      tray: makeFakeTex(),
      stickerSheet: makeFakeTex(),
    };
    handle.updateTextures(texturesB);
    expect(pivot!.rotation.y).toBeCloseTo(-(95 * Math.PI) / 180, 4);

    handle.dispose();
    Object.values(texturesA).forEach((t) => t.dispose());
    Object.values(texturesB).forEach((t) => t.dispose());
  });

  it("PrintStudioView exposes explicit Fill (Cover) and Fit (Contain) segmented buttons", async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      switch (cmd) {
        case "list_saved_print_designs_cmd":
          return [];
        case "default_print_output_dir_cmd":
          return "C:\\Users\\Test\\Documents\\ColdShelf\\PrintStudio";
        case "next_catalog_number_cmd":
          return "#006";
        case "generate_qr_matrix_cmd":
          return { side: 5, modules: Array(25).fill(false) };
        default:
          return null;
      }
    });

    render(<PrintStudioView games={[SAMPLE_GAME]} initialGame={SAMPLE_GAME} />);

    const fillButtons = await screen.findAllByRole("button", { name: "Fill (Cover)" });
    const fitButtons = await screen.findAllByRole("button", { name: "Fit (Contain)" });
    expect(fillButtons.length).toBeGreaterThanOrEqual(1);
    expect(fitButtons.length).toBeGreaterThanOrEqual(1);
    expect(fillButtons[0].getAttribute("aria-pressed")).toBe("true");
    expect(fitButtons[0].getAttribute("aria-pressed")).toBe("false");

    fireEvent.click(fitButtons[0]);
    expect(fitButtons[0].getAttribute("aria-pressed")).toBe("true");
    expect(fillButtons[0].getAttribute("aria-pressed")).toBe("false");
  });

  it("SceneSvgRenderer and serializeSceneToSvgString render unified BoxArtScene primitives and prevent canvas tainting", () => {
    const design = buildAutoDesign(SAMPLE_GAME, "#008", "bluray_case");
    const mockScene: BoxArtScene = {
      template: "bluray_case",
      widthMm: 297,
      heightMm: 210,
      bleedMm: 3,
      includePrintMarks: false,
      panels: [{ id: "front", kind: "front", rect: { x: 155.5, y: 20, w: 129.5, h: 161 } }],
      interactiveSlots: [],
      primitives: [
        {
          kind: "rect",
          x: 155.5,
          y: 20,
          w: 129.5,
          h: 161,
          fill: "#090A0D",
          fillOpacity: 1,
          stroke: null,
          strokeWidth: 0,
          strokeOpacity: 0,
        },
        {
          kind: "clipped_image",
          clipId: "c1",
          slot: "cover",
          x: 155.5,
          y: 20,
          w: 129.5,
          h: 161,
          transform: DEFAULT_IMAGE_TRANSFORM,
          defaultFitContain: false,
        },
        {
          kind: "clipped_image",
          clipId: "c2",
          slot: "hero",
          x: 155.5,
          y: 20,
          w: 129.5,
          h: 40,
          transform: DEFAULT_IMAGE_TRANSFORM,
          defaultFitContain: false,
        },
        {
          kind: "text_line",
          x: 160,
          y: 170,
          text: "Portal 2 Unified Scene",
          fontRole: "body_bold",
          sizeMm: 4,
          color: "#F3F5F8",
          opacity: 1,
          align: "left",
          rotationDeg: 0,
        },
      ],
    };

    const dataUri = "data:image/png;base64,iVBORw0KGgo=";
    const svgStr = serializeSceneToSvgString(
      mockScene,
      mockScene.panels[0].rect,
      { cover: dataUri, hero: "https://untrusted.example/hero.png" },
      {},
      512,
      640,
    );
    expect(svgStr).toContain("Portal 2 Unified Scene");
    expect(svgStr).toContain(dataUri);
    // External non-data URLs must be omitted in SVG-to-Canvas serialization to avoid tainted canvas
    expect(svgStr).not.toContain("https://untrusted.example/hero.png");

    render(
      <svg viewBox="0 0 297 210">
        <SceneSvgRenderer
          scene={mockScene}
          design={design}
          slotUrls={{ cover: dataUri }}
          naturalSizes={{}}
          t={i18n.t.bind(i18n)}
        />
      </svg>,
    );
    expect(screen.getByText("Portal 2 Unified Scene")).toBeTruthy();

    const err = new IpcBridgeUnavailableError("get_grouped_library_cmd");
    expect(err.command).toBe("get_grouped_library_cmd");
    expect(err.name).toBe("IpcBridgeUnavailableError");
  });
});
