import type { StoreHandoff, StoreKind } from "../../types/ipc";

export const CONSOLE_STORE_NOTICE_KEYS: Record<Exclude<StoreHandoff, "requested">, string> = {
  epicInstall: "gameDetail.epicInstallNotice",
  epicLibrary: "gameDetail.epicLibraryNotice",
  xboxApp: "gameDetail.xboxAppNotice",
  xboxProduct: "gameDetail.xboxProductNotice",
  gogGame: "gameDetail.gogGameNotice",
  gogInstall: "gameDetail.gogInstallNotice",
  eaClient: "gameDetail.eaClientNotice",
  amazonInstall: "gameDetail.amazonInstallNotice",
  ubisoftClient: "gameDetail.ubisoftClientNotice",
  ubisoftLaunch: "gameDetail.ubisoftLaunchNotice",
  ubisoftInstall: "gameDetail.ubisoftInstallNotice",
  manualLaunch: "gameDetail.manualLaunchNotice",
  emulatorLaunch: "gameDetail.emulatorLaunchNotice",
  storeWebFallback: "gameDetail.storeWebFallbackNotice",
};

export function getConsoleStoreActionLabelKey(store: StoreKind, installed: boolean): string {
  switch (store) {
    case "steam":
      return installed ? "gameDetail.playSteam" : "gameDetail.installSteam";
    case "epic":
      return installed ? "gameDetail.playEpic" : "gameDetail.installEpic";
    case "xbox":
      return installed ? "gameDetail.playXbox" : "gameDetail.openXbox";
    case "ea":
      return installed ? "gameDetail.playEa" : "gameDetail.openEa";
    case "amazon":
      return installed ? "gameDetail.playAmazon" : "gameDetail.openAmazonInstall";
    case "ubisoft":
      return installed ? "gameDetail.playUbisoft" : "gameDetail.installUbisoft";
    case "gog":
      return installed ? "gameDetail.playGog" : "gameDetail.installGog";
    case "playstation":
      return "gameDetail.openPlaystation";
    case "manual":
      return "gameDetail.playManual";
  }
}
