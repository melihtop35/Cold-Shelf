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
import { TemplatePaletteControls } from "../components/print-studio/inspector/TemplatePaletteControls";
import { PrintStudioView } from "../components/print-studio/PrintStudioView";
import {
  computeSlotImageRect,
  serializeSceneToSvgString,
} from "../components/print-studio/boxArtTextureRenderer";
import { SceneSvgRenderer } from "../components/print-studio/canvas/SceneSvgRenderer";
import { BoxArtSvgCanvas } from "../components/print-studio/canvas/BoxArtSvgCanvas";
import { applyLightingPresetToScene, LIGHTING_PRESETS } from "../components/print-studio/lightingPresets";
import { buildPhysicalModelForDesign, buildPrintableCaseModel } from "../components/print-studio/physicalModels3d";
import { buildAutoDesign, DEFAULT_IMAGE_TRANSFORM } from "../components/print-studio/templates";
import { papercraftLayout } from "../components/print-studio/papercraftLayout";
import {
  IpcBridgeUnavailableError,
  PHYSICAL_SPECS,
  saveStudioSnapshotPng,
  type BoxArtScene,
  type PrintableCase,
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

  it.each(["bluray_case", "dvd_case", "cd_jewel"] as const)(
    "shows a 120 mm optical disc in the %s preview",
    (template) => {
      const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
      const textures = {
        front: makeTex(), back: makeTex(), spine: makeTex(),
        disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
      };
      const design = buildAutoDesign(SAMPLE_GAME, "#005", template);
      design.mediaHolder = "optical_disc";
      const handle = buildPhysicalModelForDesign(design, textures);
      handle.group.updateMatrixWorld(true);
      const disc = handle.group.getObjectByName("optical-disc");
      expect(disc).toBeTruthy();
      const bounds = new THREE.Box3().setFromObject(disc!);
      expect(bounds.max.x - bounds.min.x).toBeCloseTo(120 * 0.02, 5);
      expect(bounds.max.y - bounds.min.y).toBeCloseTo(120 * 0.02, 5);
      handle.dispose();
      Object.values(textures).forEach((texture) => texture.dispose());
    },
  );

  it("shows the single print layout and animates the assembled case separately", () => {
    const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeTex(), back: makeTex(), spine: makeTex(),
      disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
    };
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "dvd_case");
    design.mediaHolder = "optical_disc";
    const part: Omit<PrintableCase["parts"][number], "name"> = {
      verticesMm: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
      triangles: [[0, 1, 2]],
      assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1],
    };
    const printable: PrintableCase = {
      parts: [
        { ...part, name: "body" },
        { ...part, name: "lid" },
        { ...part, name: "holder", assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 67.5, 95, 1.4, 1] },
      ],
      printParts: [{ ...part, name: "body" }, { ...part, name: "lid" }, { ...part, name: "holder" }],
      outerWidthMm: 135,
      outerHeightMm: 190,
      outerDepthMm: 14,
      hingeOriginMm: [2.6, 0, 11.8],
    };
    const print = buildPrintableCaseModel(design, printable, textures, false);
    const art = buildPrintableCaseModel(design, printable, textures, true);
    expect(print.group.getObjectByName("printable-body")).toBeTruthy();
    expect(print.group.getObjectByName("printable-lid")).toBeTruthy();
    expect(print.group.getObjectByName("printable-holder")).toBeTruthy();
    const lid = art.group.getObjectByName("printable-lid")!;
    expect(lid.parent!.position.toArray()).toEqual([2.6, 0, 11.8]);
    expect(print.group.getObjectByName("optical-disc")).toBeUndefined();
    expect(art.group.getObjectByName("optical-disc")).toBeTruthy();
    art.updateAnimation(1, { openAngleDeg: 90, discPopped: false, isFlipped: false, foldProgress: 0, appliedStickers: false });
    expect(lid.parent!.rotation.y).toBeCloseTo(-Math.PI / 2);
    print.dispose();
    art.dispose();
    Object.values(textures).forEach((texture) => texture.dispose());
  });

  it("places CD media on the modular holder and prints three separate parts", () => {
    const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeTex(), back: makeTex(), spine: makeTex(),
      disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
    };
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "cd_jewel");
    const part: Omit<PrintableCase["parts"][number], "name"> = {
      verticesMm: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
      triangles: [[0, 1, 2]],
      assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 2.5, 3, 2.4, 1],
    };
    const printable: PrintableCase = {
      parts: [
        { ...part, name: "body", assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] },
        { ...part, name: "lid" },
        { ...part, name: "holder", assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 75.5, 62.5, 1.4, 1] },
      ],
      printParts: [{ ...part, name: "body" }, { ...part, name: "lid" }, { ...part, name: "holder" }],
      outerWidthMm: 142,
      outerHeightMm: 125,
      outerDepthMm: 10,
      hingeOriginMm: [2.6, 0, 7.8],
    };
    const handle = buildPrintableCaseModel(design, printable, textures, true);
    const print = buildPrintableCaseModel(design, printable, textures, false);
    expect(handle.group.getObjectByName("printable-holder")).toBeTruthy();
    expect(handle.group.getObjectByName("optical-disc")!.position.z).toBeCloseTo(5.8);
    expect(print.group.getObjectByName("printable-holder")!.position.x).toBeGreaterThan(0);
    expect(print.group.getObjectByName("printable-body")).toBeTruthy();
    expect(print.group.getObjectByName("printable-lid")).toBeTruthy();
    print.dispose();
    handle.dispose();
    Object.values(textures).forEach((texture) => texture.dispose());
  });

  it("places the Blu-ray disc at the receiver and the USB beside it on the case floor", () => {
    const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeTex(), back: makeTex(), spine: makeTex(),
      disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
    };
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "bluray_case");
    const part: Omit<PrintableCase["parts"][number], "name"> = {
      verticesMm: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
      triangles: [[0, 1, 2]],
      assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1],
    };
    const printable: PrintableCase = {
      parts: [
        { ...part, name: "body" },
        { ...part, name: "lid" },
        { ...part, name: "holder", assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 68.5, 85, 1.4, 1] },
      ],
      printParts: [],
      outerWidthMm: 135,
      outerHeightMm: 170,
      outerDepthMm: 14,
      hingeOriginMm: [2.6, 0, 11.8],
    };
    design.mediaHolder = "optical_disc";
    const discView = buildPrintableCaseModel(design, printable, textures, true);
    expect(discView.group.getObjectByName("optical-disc")!.position.x).toBe(68.5);
    design.mediaHolder = "modular_usb";
    design.usbCradle = { connector: "usb_a", bodyWidthMm: 20, bodyThicknessMm: 10, bodyLengthMm: 54.5 };
    const usbView = buildPrintableCaseModel(design, printable, textures, true);
    const usb = usbView.group.getObjectByName("printable-modular_usb-media")!;
    expect(usb.position.x).toBeCloseTo(84.1);
    expect(usb.position.y).toBeCloseTo(85);
    expect(usb.position.z - 10 / 2).toBeCloseTo(1.4);
    expect(usb.position.z + 10 / 2).toBeLessThan(14 - 1.4);
    usbView.updateAnimation(1, { openAngleDeg: 0, discPopped: false, isFlipped: false, foldProgress: 0, appliedStickers: false });
    expect(usb.position.z - 10 / 2).toBeCloseTo(1.4);
    expect(usb.position.z + 10 / 2).toBeCloseTo(11.4);
    discView.dispose();
    usbView.dispose();
    Object.values(textures).forEach((texture) => texture.dispose());
  });

  it.each([
    ["cd_jewel", 142, 125, 10, 1.25],
    ["bluray_case", 135, 170, 14, 1.65],
    ["dvd_case", 135, 190, 14, 1.65],
  ] as const)("fits artwork to the %s lid and body and opens to 180 degrees", (template, w, h, depth, inset) => {
    const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeTex(), back: makeTex(), spine: makeTex(),
      disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
    };
    const design = buildAutoDesign(SAMPLE_GAME, "#005", template);
    const part: Omit<PrintableCase["parts"][number], "name"> = {
      verticesMm: [[0, inset, 0], [w, inset, 0], [0, h - inset, 0]],
      triangles: [[0, 1, 2]],
      assemblyTransform: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1],
    };
    const printable: PrintableCase = {
      parts: [
        { ...part, name: "body" },
        {
          ...part,
          name: "lid",
          verticesMm: [[0, 0, 0], [w, 0, 0], [w, h, 0], [0, h, 0]],
          triangles: [[0, 2, 1], [0, 3, 2]],
          assemblyTransform: [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, -1, 0, 0, h, depth, 1],
        },
        { ...part, name: "holder" },
      ],
      printParts: [],
      outerWidthMm: w,
      outerHeightMm: h,
      outerDepthMm: depth,
      hingeOriginMm: [2.6, 0, depth - 2.2],
    };
    const state = { openAngleDeg: 180, discPopped: false, isFlipped: false, foldProgress: 0, appliedStickers: false };
    const handle = buildPrintableCaseModel(design, printable, textures, true);
    const front = handle.group.getObjectByName("printable-front-art") as THREE.Mesh<THREE.PlaneGeometry>;
    const back = handle.group.getObjectByName("printable-back-art") as THREE.Mesh<THREE.PlaneGeometry>;
    expect(front.geometry.parameters.width).toBeCloseTo(w - 8);
    expect(front.geometry.parameters.height).toBeCloseTo(h - 3.6);
    expect(front.matrix.elements[12] + printable.hingeOriginMm[0]).toBeCloseTo(w / 2 + 2.2);
    expect(front.matrix.elements[12] + printable.hingeOriginMm[0] - front.geometry.parameters.width / 2).toBeCloseTo(6.2);
    expect(back.geometry.parameters.height).toBeCloseTo(h - 2 * inset);
    expect(back.position.y).toBeCloseTo(h / 2);
    const lid = handle.group.getObjectByName("printable-lid")!;
    const expectFrontVisible = () => {
      handle.group.updateMatrixWorld(true);
      const center = front.getWorldPosition(new THREE.Vector3());
      const normal = new THREE.Vector3(0, 0, 1).transformDirection(front.matrixWorld);
      const ray = new THREE.Raycaster(center.clone().addScaledVector(normal, 0.1), normal.clone().negate());
      expect(ray.intersectObjects([front, lid])[0]?.object).toBe(front);
    };
    expect((front.material as THREE.MeshPhysicalMaterial).map).toBe(textures.front);
    expectFrontVisible();
    handle.updateAnimation(2, { ...state, openAngleDeg: 90 });
    expectFrontVisible();
    handle.updateAnimation(2, state);
    expect(front.parent!.rotation.y).toBeCloseTo(-Math.PI, 5);
    expectFrontVisible();
    handle.updateAnimation(2, { ...state, openAngleDeg: 240 });
    expect(front.parent!.rotation.y).toBeCloseTo(-Math.PI, 5);
    const initiallyOpen = buildPrintableCaseModel(design, printable, textures, true, { ...state, openAngleDeg: 240 });
    expect(initiallyOpen.group.getObjectByName("printable-lid")!.parent!.rotation.y).toBeCloseTo(-Math.PI);
    initiallyOpen.dispose();
    handle.dispose();
    Object.values(textures).forEach((texture) => texture.dispose());
  });

  it.each([
    ["cd_jewel", "6.1"],
    ["bluray_case", "10.1"],
    ["dvd_case", "10.1"],
  ] as const)("limits the %s USB thickness without silently changing saved values", (template, limit) => {
    const design = buildAutoDesign(SAMPLE_GAME, "#005", template);
    design.mediaHolder = "modular_usb";
    design.usbCradle.bodyThicknessMm = 15;
    const onChangeDesign = vi.fn();
    render(<TemplatePaletteControls design={design} onChangeDesign={onChangeDesign} onSelectPaletteMode={vi.fn()} />);
    const thickness = screen.getByLabelText(/USB Body Thickness/i) as HTMLInputElement;
    expect(thickness.max).toBe(limit);
    expect(thickness.step).toBe("0.1");
    expect(screen.getByRole("alert").textContent).toContain(`${limit} mm`);
    expect(design.usbCradle.bodyThicknessMm).toBe(15);
    fireEvent.click(screen.getByRole("button", { name: "Apply maximum" }));
    expect(onChangeDesign).toHaveBeenCalledWith(
      { usbCradle: { ...design.usbCradle, bodyThicknessMm: Number(limit) } },
    );
    expect((screen.getByLabelText(/USB Body Width/i) as HTMLInputElement).max).toBe("30");
    expect((screen.getByLabelText(/USB Body Length/i) as HTMLInputElement).max).toBe("75");
  });

  it("models the pocket card as two adjacent folded sheet layers", () => {
    const makeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeTex(), back: makeTex(), spine: makeTex(),
      disc: makeTex(), tray: makeTex(), stickerSheet: makeTex(),
    };
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "game_card");
    design.cardstockThicknessMm = 0.8;
    const handle = buildPhysicalModelForDesign(design, textures);
    handle.group.updateMatrixWorld(true);
    const front = handle.group.getObjectByName("card-front-layer");
    const back = handle.group.getObjectByName("card-back-layer");
    expect(front).toBeTruthy();
    expect(back).toBeTruthy();
    const frontBox = new THREE.Box3().setFromObject(front!);
    const backBox = new THREE.Box3().setFromObject(back!);
    const thickness = design.cardstockThicknessMm * 0.02 * 1.6;
    expect(frontBox.max.z - frontBox.min.z).toBeCloseTo(thickness, 6);
    expect(backBox.max.z - backBox.min.z).toBeCloseTo(thickness, 6);
    expect(frontBox.min.z).toBeCloseTo(backBox.max.z, 6);
    expect(frontBox.max.x - frontBox.min.x).toBeCloseTo(
      PHYSICAL_SPECS.gameCard.widthMm * 0.02 * 1.6, 6,
    );
    handle.dispose();
    Object.values(textures).forEach((texture) => texture.dispose());
  });

  it("explains the one-piece card and allows choosing its sheet thickness", async () => {
    const design = buildAutoDesign(SAMPLE_GAME, "#005", "game_card");
    const onChangeDesign = vi.fn();
    render(
      <TemplatePaletteControls
        design={design}
        onChangeDesign={onChangeDesign}
        onSelectPaletteMode={vi.fn()}
      />,
    );
    expect(screen.getByText(/cut the card as one piece/i)).toBeTruthy();
    const slider = screen.getByRole("slider", { name: /material thickness/i });
    fireEvent.change(slider, { target: { value: "0.8" } });
    expect(onChangeDesign).toHaveBeenCalledWith({ cardstockThicknessMm: 0.8 });
  });

  it("explains how to assemble the book sleeve and protect the media", () => {
    render(
      <TemplatePaletteControls
        design={buildAutoDesign(SAMPLE_GAME, "#005", "papercraft_insert")}
        onChangeDesign={vi.fn()}
        onSelectPaletteMode={vi.fn()}
      />,
    );
    expect(screen.getByRole("alert").textContent).toMatch(/insert the tab into the slit/i);
    expect(screen.getByRole("alert").textContent).toMatch(/separate soft sleeve/i);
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
    expect(angleSlider.max).toBe("180");
    expect(angleSlider.value).toBe("110");
    fireEvent.change(angleSlider, { target: { value: "180" } });
    expect(angleSlider.value).toBe("180");
    fireEvent.change(angleSlider, { target: { value: "45" } });
    expect(angleSlider.value).toBe("45");
    fireEvent.click(screen.getByRole("button", { name: "Print geometry" }));
    expect(screen.queryByLabelText(/Open Angle/i)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Finished design" }));
    expect(screen.getByLabelText(/Open Angle/i)).toBeTruthy();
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
            outputStlPaths: ["C:\\Models\\case.stl", "C:\\Models\\case_lid.stl", "C:\\Models\\case_holder.stl"],
            outerDepthMm: 14.0,
            template: "bluray_case",
            mode: req.mode,
            mediaHolder: req.design.mediaHolder,
            triangleCount: 2468,
            bytesWritten: 123484,
            bboxWidthMm: 142.0,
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

    // Switch STL mode to Full Printable Case + Modular Holder and click Export 1:1 STL
    const fullCaseBtn = screen.getByRole("button", { name: /Full Printable Case \+ Modular Holder/i });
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
      await screen.findByText(/Bounding Box: 142\.0 × 171\.0 × 7\.0 mm · Triangles: 2468/i),
    ).toBeTruthy();
    const saved = await screen.findByText(/Three STL parts saved/i);
    expect(saved.textContent).toContain("C:\\Models\\case.stl");
    expect(saved.textContent).toContain("C:\\Models\\case_lid.stl");
    expect(saved.textContent).toContain("C:\\Models\\case_holder.stl");

    // Verify all 4 modular media holders switch cleanly
    for (const label of [/Optical Disc Hub/i, /MicroSD Card Bay/i, /Full SD Card Bay/i, /Modular USB Cradle/i]) {
      const btn = screen.getByRole("button", { name: label });
      fireEvent.click(btn);
      expect(btn.getAttribute("aria-pressed")).toBe("true");
    }

    const templateSelect = screen.getByLabelText(/Template Geometry/i);
    for (const template of ["game_card", "papercraft_insert", "sticker_sheet"] as const) {
      fireEvent.change(templateSelect, { target: { value: template } });
      expect(screen.queryByRole("button", { name: /Export 1:1 STL/i })).toBeNull();
      expect(screen.getByRole("button", { name: /Export 300 DPI Vector PDF/i })).toBeTruthy();
    }

    fireEvent.change(templateSelect, { target: { value: "dvd_case" } });
    expect(screen.getByRole("button", { name: /Export 1:1 STL/i })).toBeTruthy();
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

  it("book sleeve keeps the full-sized media between its connected panels", () => {
    const makeFakeTex = () => new THREE.CanvasTexture(document.createElement("canvas"));
    const textures = {
      front: makeFakeTex(),
      back: makeFakeTex(),
      spine: makeFakeTex(),
      disc: makeFakeTex(),
      tray: makeFakeTex(),
      stickerSheet: makeFakeTex(),
    };

    const cases = (["optical_disc", "micro_sd", "full_sd", "modular_usb"] as const)
      .flatMap((mediaHolder) => [0.1, 0.45, 1].map((thickness) => ({ mediaHolder, thickness })));
    for (const { mediaHolder, thickness } of cases) {
      const design = buildAutoDesign(SAMPLE_GAME, "#005", "papercraft_insert");
      design.mediaHolder = mediaHolder;
      design.cardstockThicknessMm = thickness;
      design.microSdBackupSlot = true;
      design.usbCradle.bodyThicknessMm = 15;

      const handle = buildPhysicalModelForDesign(design, textures, {
        openAngleDeg: 0,
        discPopped: false,
        isFlipped: false,
        foldProgress: 1,
        appliedStickers: false,
      });
      handle.group.updateMatrixWorld(true);

      const boundsFor = (name: string) => {
        const object = handle.group.getObjectByName(name);
        expect(object, `Missing ${name} for ${mediaHolder}`).toBeTruthy();
        return new THREE.Box3().setFromObject(object!);
      };
      const mediaBounds = boundsFor("fold-media");
      const baseBounds = boundsFor("fold-center-panel");
      const topFlapBounds = boundsFor("fold-top-flap");
      const bottomFlapBounds = boundsFor("fold-bottom-flap");
      const outerBounds = boundsFor("fold-outer-cover");

      expect(mediaBounds.min.z).toBeGreaterThan(baseBounds.max.z);
      expect(topFlapBounds.min.z).toBeGreaterThan(mediaBounds.max.z);
      expect(bottomFlapBounds.min.z).toBeGreaterThan(mediaBounds.max.z);
      expect(outerBounds.min.z + 0.00001).toBeGreaterThanOrEqual(
        Math.max(topFlapBounds.max.z, bottomFlapBounds.max.z),
      );
      if (mediaHolder === "optical_disc") {
        expect(mediaBounds.max.x - mediaBounds.min.x).toBeCloseTo(120 * 0.02, 2);
      }

      const spinePivot = handle.group.getObjectByName("fold-spine-pivot")!;
      const coverPivot = handle.group.getObjectByName("fold-cover-pivot")!;
      const returnPivot = handle.group.getObjectByName("fold-return-pivot")!;
      expect(spinePivot.parent).toBe(handle.group);
      expect(coverPivot.parent).toBe(spinePivot);
      expect(returnPivot.parent).toBe(coverPivot);
      expect(spinePivot.position.z).toBe(0);
      expect(coverPivot.position.z).toBe(0);
      const tab = handle.group.getObjectByName("fold-lock-tab") as THREE.Mesh;
      const tabOrigin = tab.getWorldPosition(new THREE.Vector3());
      expect(tabOrigin.x).toBeCloseTo(baseBounds.min.x, 5);
      expect(tabOrigin.z).toBeCloseTo(design.cardstockThicknessMm * 0.02, 5);
      const positions = tab.geometry.getAttribute("position");
      const tuckedVertices = Array.from({ length: positions.count }, (_, i) =>
        new THREE.Vector3().fromBufferAttribute(positions, i).applyMatrix4(tab.matrixWorld),
      );
      expect(tuckedVertices.some((v) =>
        v.x > baseBounds.min.x + 5.5 * 0.02 && v.z < baseBounds.min.z,
      )).toBe(true);
      if (mediaHolder !== "optical_disc") {
        expect(boundsFor("fold-media-strap").max.z).toBeLessThan(outerBounds.min.z);
      }
      const spineLength = papercraftLayout(design).spine * 0.02;
      for (const foldProgress of [0, 0.2, 0.4, 0.6, 0.8, 1]) {
        handle.updateAnimation(1, {
          openAngleDeg: 0, discPopped: false, isFlipped: false, foldProgress, appliedStickers: false,
        });
        handle.group.updateMatrixWorld(true);
        const spineEnd = spinePivot.localToWorld(new THREE.Vector3(spineLength, 0, 0));
        const coverStart = coverPivot.getWorldPosition(new THREE.Vector3());
        expect(spineEnd.distanceTo(coverStart)).toBeLessThan(1e-8);
        expect(spinePivot.position.z).toBe(0);
      }

      handle.dispose();
    }

    Object.values(textures).forEach((texture) => texture.dispose());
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

  it("isolates wheel scrolling over image slots while retaining active-slot zoom", async () => {
    const design = buildAutoDesign(SAMPLE_GAME, "#008", "bluray_case");
    const scene: BoxArtScene = {
      template: "bluray_case",
      widthMm: 297,
      heightMm: 210,
      bleedMm: 3,
      includePrintMarks: false,
      panels: [],
      primitives: [],
      interactiveSlots: [
        { id: "cover", slot: "cover", rect: { x: 0, y: 0, w: 100, h: 100 } },
        { id: "hero", slot: "hero", rect: { x: 100, y: 0, w: 100, h: 100 } },
      ],
    };
    mockInvoke.mockResolvedValue(scene);
    const onChangeDesign = vi.fn();
    const { container } = render(
      <BoxArtSvgCanvas
        design={design}
        activeSlot="cover"
        onSelectSlot={vi.fn()}
        coverUrl={null}
        heroUrl={null}
        logoUrl={null}
        backBgUrl={null}
        spineUrl={null}
        discUrl={null}
        screenshotUrls={[]}
        qrMatrix={null}
        canUndo={false}
        canRedo={false}
        onUndo={vi.fn()}
        onRedo={vi.fn()}
        onChangeDesign={onChangeDesign}
        onOpenGalleryForSlot={vi.fn()}
        onUploadImageToSlot={vi.fn()}
      />,
    );
    await waitFor(() => expect(container.querySelector('[data-image-slot="cover"]')).not.toBeNull());
    const cover = container.querySelector('[data-image-slot="cover"]')!;
    const hero = container.querySelector('[data-image-slot="hero"]')!;
    const svg = cover.closest("svg")!;

    for (const ctrlKey of [false, true]) {
      const event = new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: -100, ctrlKey });
      fireEvent(cover, event);
      expect(event.defaultPrevented).toBe(true);
    }
    expect(onChangeDesign).toHaveBeenCalledTimes(2);
    expect(onChangeDesign).toHaveBeenLastCalledWith(
      expect.objectContaining({ coverZoom: 1.08, coverTransform: expect.objectContaining({ zoom: 1.08 }) }),
      false,
    );

    const inactiveEvent = new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: 100 });
    fireEvent(hero, inactiveEvent);
    expect(inactiveEvent.defaultPrevented).toBe(true);
    expect(onChangeDesign).toHaveBeenCalledTimes(2);

    const backgroundEvent = new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: 100 });
    fireEvent(svg.firstElementChild!, backgroundEvent);
    expect(backgroundEvent.defaultPrevented).toBe(false);
  });
});
