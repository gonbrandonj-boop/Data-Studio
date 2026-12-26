// The legacy screens, each loaded on first use: the startup chunk keeps its room under 650 kB.
import { lazy } from "react";

// A client's tab is the legacy main view: its Client, Server and Databases roots, the client's tree under the first.
export const LegacyHome = lazy(() => import("./LegacyHome"));
export const ExtractDialog = lazy(() => import("./ExtractDialog"));
// A data.spk is never written: its changed files go into a new copy of it.
export const SpkCopyDialog = lazy(() => import("./SpkCopy"));
// Encrypt or decrypt one .SData into a new file beside it; needs no client and no project.
export const SDataTool = lazy(() => import("./SDataTool"));
// The switch that opens .sah and .patch from Windows, on Home without a project.
export const OpenFromWindowsDialog = lazy(() => import("./OpenFromWindows"));
export const SahKeysDialog = lazy(() => import("./SahKeys"));
export const BuildDialog = lazy(() => import("./BuildDialog"));
// Importing files or a folder into the client.
export const ImportDialog = lazy(() => import("./ImportDialog"));
// Make patch, and Open a patch or Apply patches (read only, or into the change list).
export const MakePatch = lazy(() => import("./MakePatch"));
// Which tables and item files two clients do not have alike.
export const CompareClients = lazy(() => import("./CompareClients"));
export const ApplyPatches = lazy(() => import("./ApplyPatches"));
// Add… and Connect… of the Databases root.
export const DbConnect = lazy(() => import("./DbConnect"));
// An open connection's tables, read only, under the Databases root.
export const DbTables = lazy(() => import("./DbTables"));
// An old client's .3DC, .3DO, .SMOD, .VANI and .DG, read as the client reads them; its .MLX.
export const LegacyModel = lazy(() => import("./LegacyModel"));
// An old client's .ANI, read as the client reads it, in the model viewer's skeleton player.
export const LegacyClip = lazy(() => import("./LegacyClip"));
// An old client's .EFT, .3DE and .Seff, read as the client reads them, in the effect inspector.
export const LegacyEffect = lazy(() => import("./LegacyEffect"));
// An old client's .wld, .zon, .wtr, .mani and .env, read as the client reads them, in the map layers.
export const LegacyMap = lazy(() => import("./LegacyMap"));
// Every map of a client and its linked server, each opened in its map editor.
export const LegacyMaps = lazy(() => import("./LegacyMaps"));
export const EffectWorkspace = lazy(() => import("./effects/EffectWorkspace"));
// A tab on one file of a client (the text editor, or hex), and the files beside data.sah.
export const LegacyFile = lazy(() => import("./LegacyFile"));
export const ClientFolder = lazy(() => import("./ClientFolder"));
export const ClientRecords = lazy(() => import("./ClientRecords"));
// A 3D scene being built: a model's source project of several objects, of no client.
export const SceneTab = lazy(() => import("./scene/SceneTab"));
// The old server's Data folder under the Server root.
export const ServerTree = lazy(() => import("./ServerTree"));
// A client's table and the linked server's copy, side by side.
export const PairView = lazy(() => import("./PairView"));
/** The backend's words (legacy/server.rs `AT_START`). */
export const SERVER_AT_START =
  "The server reads these files at its start: it takes a saved file when it starts again.";
// The Inspector's Format for an old client's entry, its exact format named by the reader that opens it.
export const LegacyFormat = lazy(() => import("./LegacyFormat"));
// Check client, the damaged and odd files of an open client, read only.
export const ClientCheck = lazy(() => import("./ClientCheck"));
export const LinkCheck = lazy(() => import("../LinkCheck"));
