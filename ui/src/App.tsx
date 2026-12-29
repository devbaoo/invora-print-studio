import React, { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { createUpdater } from './lib/updater';
import { PrintBasis } from './components/PrintBasis';
import { useLayoutProfile } from './lib/useLayoutProfile';
import { ask } from '@tauri-apps/plugin-dialog';
import { initialPlateRequest, layerAllowed, needsRepack, plateMembers, plateOptions, promptDestinations, presetReceipt, rememberPlate, requiredMargin, resetWideBrims, reviewVisibility, writePreset, type PlateProfile } from './lib/plateLayout';
import { splitCopy } from './lib/splitCopy';
import { CanvasTools, ShortcutSearch } from "./components/StudioChrome";
import { editFit, strokeIntent, strokeGeometry, createSplitSession, canExport, cutMode, inspectPair, toggleHidden, sourceStroke, withSourceStroke, leavesDraft, openInitialDocument } from "./lib/splitSession";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Calculator,
  ChevronDown,
  Download,
  Keyboard,
  Mouse,
  PanelRightOpen,
  Printer,
  FileBox,
  FolderOpen,
  Moon,
  Scissors,
  Settings2,
  Sliders,
  Sparkles,
  Sun,
  Upload,
} from "lucide-react";
import {
  updateHost,
  computeCost,
  exportPreset,
  exportSplit,
  refreshSource,
  getEnvironment,
  getInitialFile,
  installPreset,
  invalidateSplit,
  isTauriRuntime,
  loadModel,
  pickModelFile,
  pickSavePath,
  plateErrorMessage,
  recordActual,
  revealPath,
  runSlicer,
  savePrices,
  setCostInputs,
  SplitError,
  splitByColor,
  splitDestinations,
  splitMulti,
  strokeToCut,
  suggestCuts,
} from "./lib/api";
import { COPY } from "./lib/i18n";
import { matchShortcut, type BrushAction } from "./lib/shortcuts.ts";
import {
  DEFAULT_BUSINESS_SETTINGS,
  DEFAULT_COST_OVERRIDES,
  DEFAULT_POWER_SETTINGS,
  DEFAULT_PRESET_REQUEST,
  type BusinessSettings,
  type CameraPreset,
  type CostOverrides,
  type CutSpecDto,
  type EnvironmentDto,
  type Lang,
  type LoadModelResponse,
  type PowerSettings,
  type PresetRequest,
  type SmallPatchPolicy,
  type SplitRequestDto,
  type MultiSplitResponseDto,
  type ThemeMode,
  type ViewportTool,
  type WorkflowTab,
} from "./lib/types";
import { Viewport3D } from "./components/Viewport3D";
import { ErrorBoundary } from "./components/ErrorBoundary";
import {
  InvoraLogoMark,
  StudioButton,
  ToastStack,
  type ToastItem,
} from "./components/StudioPrimitives";
import { AnalyzeTab } from "./tabs/AnalyzeTab";
import { PresetTab } from "./tabs/PresetTab";
import { SplitTab } from "./tabs/SplitTab";
import { CostTab } from "./tabs/CostTab";
import { InstallTab } from "./tabs/InstallTab";

const DEFAULT_SPLIT_PARAMS: SplitRequestDto = {
  mode: "auto",
  z_mm: 80,
  joint: "square_auto",
  radial_clear: 0.2,
  axial_clear: 0.25,
  chamfer: 0.6,
  min_wall: 1.6,
  arrange_plate: true,
};

export function App() {
  const [lang, setLang] = useState<Lang>("vi");
  const [theme, setTheme] = useState<ThemeMode>(() => {
    const saved = localStorage.getItem("invora_theme");
    return saved === "dark" ? "dark" : "light";
  });
  const [activeTab, setActiveTab] = useState<WorkflowTab>("analyze");
  const [searchOpen, setSearchOpen] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const [session] = useState(createSplitSession);
  const [loads] = useState(createSplitSession);
  const [resultIsSurface, setResultIsSurface] = useState(false);
  const [hiddenCutIds, setHiddenCutIds] = useState<number[]>([]);
  const [hiddenPartIds, setHiddenPartIds] = useState<number[]>([]);
  const [isolatedPart, setIsolatedPart] = useState<number | null>(null);
  const [selectedPartId, setSelectedPartId] = useState<number | null>(null);
  const [selectedPointIndex, setSelectedPointIndex] = useState<number | null>(null);
  const [pointDragMm, setPointDragMm] = useState<number | null>(null);
  const [jointFocusReq, setJointFocusReq] = useState<{reportIndex:number;seq:number} | null>(null);
  const [splitError, setSplitError] = useState<SplitError | null>(null);
  const profile = useLayoutProfile();
  const [bedView, setBedView] = useState(false);
  const [savedMembers, setSavedMembers] = useState<PlateProfile[]>([]);
  const [exportedPaths, setExportedPaths] = useState<string[]>([]);
  const editedProfiles = useRef(false);
  const reviewPresets = useRef(false);
  const [writes] = useState(createSplitSession);
  const [sourceJobs] = useState(createSplitSession);
  const [sourceBusy, setSourceBusy] = useState(false);
  const [pointMoveReq, setPointMoveReq] = useState<{deltaMm:number;seq:number} | null>(null);
  const [showJoints, setShowJoints] = useState(true);
  const [smoothRequested, setExportSmooth] = useState(true);
  const [env, setEnv] = useState<EnvironmentDto | null>(null);

  const [req, setReq] = useState<PresetRequest>(DEFAULT_PRESET_REQUEST);
  const [power, setPower] = useState<PowerSettings>(DEFAULT_POWER_SETTINGS);
  const [measurements, setMeasurements] = useState<Record<string,CostOverrides>>({});
  const [quoteJobs] = useState(createSplitSession);
  const [business, setBusiness] = useState<BusinessSettings>(DEFAULT_BUSINESS_SETTINGS);
  const [splitParams, setSplitParams] = useState<SplitRequestDto>(DEFAULT_SPLIT_PARAMS);

  const [model, setModel] = useState<LoadModelResponse | null>(null);
  const [splitResult, setSplitResult] = useState<MultiSplitResponseDto | null>(null);
  const [smallPatchPolicy, setSmallPatchPolicy] = useState<SmallPatchPolicy>("separate_unjointed");
  const [cutSpecs, setCutSpecs] = useState<CutSpecDto[]>([]);
  const [selectedCutId, setSelectedCutId] = useState<number | null>(null);
  const [tool, setTool] = useState<ViewportTool>("orbit");
  const [cutHistory, setCutHistory] = useState<CutSpecDto[][]>([]);
  const [redoCuts, setRedoCuts] = useState<CutSpecDto[][]>([]);
  const [cameraViewReq, setCameraViewReq] = useState<{ view: CameraPreset; seq: number } | null>(null);
  const [brushActionReq, setBrushActionReq] = useState<{ action: BrushAction; seq: number } | null>(null);
  const [brushDraft, setBrushDraft] = useState({ hasStrokes: false, canUndo: false, canRedo: false });
  const [wireframe, setWireframe] = useState(false);
  const [showPlate, setShowPlate] = useState(false);
  const [focusTransformSeq, setFocusTransformSeq] = useState(0);
  const cutsRef = useRef<CutSpecDto[]>([]);
  cutsRef.current = cutSpecs;
  // Mirrors of the undo/redo stacks so updates never nest inside state updaters (StrictMode-safe).
  const historyRef = useRef<CutSpecDto[][]>([]);
  const redoRef = useRef<CutSpecDto[][]>([]);
  const syncHistory = useCallback((h: CutSpecDto[][], r: CutSpecDto[][]) => {
    historyRef.current = h;
    redoRef.current = r;
    setCutHistory(h);
    setRedoCuts(r);
  }, []);
  const lastEditRef = useRef<{ id: number; at: number } | null>(null);
  const cutSeq = useRef(1);
  const [showSplitView, setShowSplitView] = useState(false);
  const [explodeMm, setExplodeMm] = useState(0);

  const [loading, setLoading] = useState(false);
  const [splitting, setSplitting] = useState(false);
  const [slicing, setSlicing] = useState(false);
  const [busyAction, setBusyAction] = useState(false);
  const [dragOver, setDragOver] = useState(false);

  const [updater] = useState(() => createUpdater(updateHost));
  const updateState = useSyncExternalStore(updater.subscribe, updater.snapshot, updater.snapshot);
  const update = updateState.info;

  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeq = useRef(1);

  const t = COPY[lang];
  const updateStatus = updateState.busy === 'restart' ? t.install.restarting : updateState.ready ? t.install.ready :
    updateState.busy === 'download' ? t.install.updating : t.install.updateAvailable;
  const reviewing = activeTab === 'split' && showSplitView && splitResult !== null;
  const drawing = tool === 'brush' || tool === 'seam';
  const draftActive = drawing && brushDraft.hasStrokes;
  const joints = useMemo(() => splitResult?.reports.flatMap(r => r.joints) ?? [], [splitResult]);
  const exportSmooth = smoothRequested && !joints.some(j => j.kind === 'square' || j.kind === 'square_auto');
  const exportReady = !splitting && !loading && !draftActive && canExport(splitResult,
    resultIsSurface ? cutSpecs.filter(c => c.enabled).length : 0);

  const profileTab = activeTab === 'analyze' || activeTab === 'preset' || activeTab === 'cost';
  const pt = splitCopy(lang);
  const plates = splitResult?.plates ?? [];
  const plateIndex = profile.input?.plate_index ?? 0;
  const plate = plates[plateIndex];
  const plateLabel = plate ? pt.plate(plateIndex+1,plates.length) : undefined;
  const layoutActive = profile.active && profile.input?.result_id === splitResult?.result_id;
  const printPlate = (reviewing && bedView) || (profileTab && layoutActive) ? plate : undefined;
  const visibility = reviewVisibility(reviewing,printPlate,{selectedPartId,isolatedPart,hiddenPartIds});
  const badLayer = !!plate && !!profile.input && !layerAllowed(profile.input.req.nozzle,
    profile.input.req.layer_height,profile.data?.bundle.effective.layer_height_mm);
  const profileError = badLayer ? plateErrorMessage('PLATE_FIT: Invalid layer height for nozzle',lang)
    : profile.error && plateErrorMessage(profile.error,lang);
  // Snapshot by original part index so packing can reorder plates or split an edited group.
  const members = plate && profile.input ? rememberPlate(savedMembers,plate,{
    req:profile.input.req, power:profile.input.power,
    margin:profile.data?.required_margin_mm ?? requiredMargin(profile.input.req),
  }) : savedMembers;
  const unsafe = needsRepack(plates,members);
  const layout = layoutActive ? profile.data : undefined;
  const printReq = layoutActive ? profile.input!.req : req;
  const printPower = layoutActive ? profile.input!.power : power;
  // A reading covers one entire print job, not the same number of grams per copy.
  const quoteScope = layoutActive ? `${profile.input!.result_id}:${plateIndex}` : 'source';
  const quoteKey = `${quoteScope}:${printReq.batch_qty}`;
  const costOverrides = measurements[quoteKey] ?? DEFAULT_COST_OVERRIDES;
  const printModel = model && layout ? { ...model, ...layout,
    analysis: {...layout.analysis, volume_cm3:layout.mesh_summary.volume_cm3},
    bundle_error:null, slicer_metrics:null } : model;
  const presetBusy = busyAction || (layoutActive ? !layout || unsafe || !exportReady : sourceBusy);
  const resetReview = useCallback(() => {
    setSplitError(null);
    writes.invalidate();
    setBedView(false);
    setExportedPaths([]);
    profile.clear();
    setHiddenPartIds([]);
    setIsolatedPart(null);
    setSelectedPartId(null);
    setJointFocusReq(null);
    setShowJoints(true);
  }, [profile.clear,writes]);
  const invalidate = useCallback(() => {
    session.invalidate();
    if (editedProfiles.current) reviewPresets.current = true;
    editedProfiles.current = false;
    setSavedMembers([]);
    setSplitResult(null);
    setResultIsSurface(false);
    setShowSplitView(false);
    setSplitting(false);
    resetReview();
    void invalidateSplit().catch(err => pushToast('err', String(err)));
  }, [session, resetReview]);
  const selectCut = useCallback((id: number | null) => {
    setSelectedCutId(id);
    setSelectedPointIndex(null);
  }, []);
  const selectPart = useCallback((id:number|null) => {
    setJointFocusReq(null);
    setSelectedPartId(id);
  }, []);
  const togglePart = useCallback((id: number) => {
    setJointFocusReq(null);
    setIsolatedPart(null);
    setHiddenPartIds(ids => toggleHidden(ids, id, isolatedPart));
  }, [isolatedPart]);
  const toggleCut = useCallback((id: number) => setHiddenCutIds(ids => toggleHidden(ids, id)), []);
  const requestView = useCallback((view: CameraPreset) => {
    setCameraViewReq(r => ({view, seq: (r?.seq ?? 0) + 1}));
  }, []);
  const showAll = () => {
    if (!reviewing) { setHiddenCutIds([]); return; }
    setHiddenPartIds([]);
    setIsolatedPart(null);
    setSelectedPartId(null);
    setJointFocusReq(null);
    requestView('fit');
  };
  const focusJoint = (reportIndex: number) => {
    const pair = splitResult?.reports[reportIndex];
    if (!resultIsSurface || !splitResult || pair?.peg_part == null) return;
    const rest = inspectPair(splitResult.preview_parts.map(p => p.part_index), pair);
    if (!rest) return;
    setBedView(false);
    setSelectedPartId(pair.peg_part);
    setHiddenPartIds(rest);
    setIsolatedPart(null);
    setShowJoints(true);
    setExplodeMm(mm => Math.max(mm, 18));
    setJointFocusReq(req => ({reportIndex, seq: (req?.seq ?? 0) + 1}));
  };

  // Single entry point for every cutSpecs mutation so Undo covers all of them.
  const mutateCuts = useCallback((fn: (prev: CutSpecDto[]) => CutSpecDto[], coalesceId?: number) => {
    const prev = cutsRef.current;
    const now = Date.now();
    const last = lastEditRef.current;
    const coalesce = coalesceId != null && last?.id === coalesceId && now - last.at < 800;
    lastEditRef.current = coalesceId != null ? { id: coalesceId, at: now } : null;
    const next = editFit(prev, fn, invalidate);
    cutsRef.current = next;
    syncHistory(coalesce ? historyRef.current : [...historyRef.current.slice(-49), prev], []);
    setCutSpecs(next);
  }, [syncHistory, invalidate]);

  // The viewport emits a single patch per finished gesture. Only numeric fields coalesce.
  const commitGesture = useCallback((id: number, patch: Partial<CutSpecDto>) => {
    mutateCuts(prev => prev.map(c => c.id === id ? {...c, ...patch} : c));
  }, [mutateCuts]);

  const pushToast = useCallback((tone: ToastItem["tone"], message: string, duration = 4500) => {
    const id = toastSeq.current++;
    setToasts((prev) => [...prev.slice(-2), { id, tone, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, duration);
  }, []);

  const leavingDraft = useCallback((next: WorkflowTab | ViewportTool | 'open') => {
    if (!leavesDraft(draftActive, tool, next)) return false;
    pushToast('info', t.workspace.draft);
    return true;
  }, [draftActive, tool, t, pushToast]);
  const navigate = useCallback((tab: WorkflowTab) => {
    if (leavingDraft(tab)) return;
    setActiveTab(tab);
    setCollapsed(false);
  }, [leavingDraft]);

  const selectBasis = (useSplit: boolean) => {
    writes.invalidate();
    if (!useSplit) { profile.useSource(); return; }
    if (splitResult && exportReady) profile.select({result_id:splitResult.result_id, plate_index:plateIndex, req, power, smooth:!resultIsSurface && exportSmooth});
  };
  const choosePlate = (index:number) => {
    if (!splitResult || !plates[index] || splitting) return;
    writes.invalidate();
    setSavedMembers(members);
    const settings = members[plates[index].placements[0].part_index];
    profile.select({result_id:splitResult.result_id,plate_index:index,smooth:false,req:settings.req,power:settings.power});
    setBedView(true);
    showAll();
  };
  const reportFailure = useCallback((error:unknown) => {
    if (!(error instanceof SplitError)) { pushToast('err', String(error)); return; }
    setSplitError(error);
    setCollapsed(false);
    if (error.cutIds.length) {
      selectCut(error.cutIds[0]);
      setHiddenCutIds(ids => ids.filter(id => !error.cutIds.includes(id)));
    }
  }, [selectCut, pushToast]);

  // Apply light/dark class on <html>
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    localStorage.setItem("invora_theme", theme);
  }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);

  // Load environment on mount
  useEffect(() => {
    getEnvironment()
      .then((e) => {
        setEnv(e);
        if (e.business) setBusiness(e.business);
      })
      .catch((err) => pushToast("err", String(err)));
  }, [pushToast]);

  useEffect(() => { if (isTauriRuntime()) void updater.initialize(); }, [updater]);
  const notifiedUpdate = useRef(false);
  useEffect(() => {
    const result = updateState.previous;
    if (notifiedUpdate.current || !result) return;
    notifiedUpdate.current = true;
    pushToast(result.ok ? 'ok' : 'err', `${result.ok ? t.install.previousOk : t.install.previousFailed} · v${result.version}`);
  }, [updateState.previous, pushToast, t]);

  const handleOpenPath = useCallback(
    async (filePath: string) => {
      if (leavingDraft('open')) return;
      const current = loads.start();
      sourceJobs.invalidate();
      setSourceBusy(false);
      setLoading(true);
      invalidate();
      reviewPresets.current = false;
      setModel(null);
      quoteJobs.invalidate();
      setMeasurements({});
      setBusiness(prev => ({...prev, market_price_vnd: null}));
      setHiddenCutIds([]);
      setCollapsed(false);
      setPointMoveReq(null);
      setSelectedPointIndex(null);
      setBrushActionReq(null);
      setBrushDraft({hasStrokes:false, canUndo:false, canRedo:false});
      lastEditRef.current = null;
      cutsRef.current = [];
      setCutSpecs([]);
      syncHistory([], []);
      setSelectedCutId(null);
      setTool("orbit");
      setShowSplitView(false);
      setExplodeMm(0);
      try {
        const res = await loadModel(filePath, {...req, preset_name:null}, power);
        if (!current()) return;
        setModel(res);
        const h = res.analysis
          ? (res.analysis.bbox_mm?.z ?? res.analysis.bbox_mm?.size_z ?? res.mesh_summary.bbox_mm[2])
          : res.mesh_summary.bbox_mm[2];
        setSplitParams((p) => ({ ...p, z_mm: Math.max(8, Math.round(h * 0.5)) }));
        if (res.bundle?.effective.preset_name) {
          setReq((prev) => ({ ...prev, preset_name: null }));
        }
        pushToast("ok", COPY[lang].loaded(res.file_name));
      } catch (err) {
        if (current()) pushToast("err", String(err));
      } finally {
        if (current()) setLoading(false);
      }
    },
    [req, power, lang, pushToast, loads, invalidate, syncHistory, leavingDraft, sourceJobs, quoteJobs],
  );

  // Windows Open With: run once, including development StrictMode effect replay.
  const [openInitial] = useState(() => openInitialDocument(loads, handleOpenPath));
  useEffect(() => {
    if (isTauriRuntime()) void openInitial(getInitialFile).catch(err => pushToast('err', String(err)));
  }, [openInitial, pushToast]);

  // Native Tauri drag-and-drop listener
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over") {
          setDragOver(true);
        } else if (event.payload.type === "leave") {
          setDragOver(false);
        } else if (event.payload.type === "drop") {
          setDragOver(false);
          const first = event.payload.paths?.[0];
          if (first) {
            void handleOpenPath(first);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [handleOpenPath]);

  const handleBrowse = useCallback(async () => {
    if (leavingDraft('open')) return;
    const picked = await pickModelFile();
    if (picked) {
      await handleOpenPath(picked);
    }
  }, [handleOpenPath, leavingDraft]);

  const updateSource = async (settings:PresetRequest, watts:PowerSettings) => {
    if (!model) return;
    const current = sourceJobs.start();
    setSourceBusy(true);
    try {
      const [bundle,cost,analysis] = await refreshSource(model,settings,watts);
      if (current()) setModel(prev => prev ? {...prev, bundle, bundle_error:null, cost,
        analysis:analysis ?? prev.analysis, slicer_metrics:cost.source === 'Slicer' ? prev.slicer_metrics : null} : prev);
    } catch (err) {
      if (current()) setModel(prev => prev ? {...prev, bundle:null, slicer_metrics:null, bundle_error:String(err)} : prev);
    } finally {
      if (current()) setSourceBusy(false);
    }
  };
  const handleUpdateReq = (patch:Partial<PresetRequest>) => {
    const next = {...printReq,...patch};
    writes.invalidate();
    if (layoutActive) { if (plate) editedProfiles.current = true; profile.update({req:next}); return; }
    setReq(next);
    void updateSource(next,power);
  };
  const handleUpdatePower = (patch:Partial<PowerSettings>) => {
    const next = {...printPower,...patch};
    writes.invalidate();
    if (layoutActive) { if (plate) editedProfiles.current = true; profile.update({power:next}); return; }
    setPower(next);
    void updateSource(req,next);
  };

  const handlePreset = async (install:boolean, includeFilament=false, fromReview=false) => {
    // Quick actions always bind to a verified split target, even after viewing the source tab.
    const split = fromReview || layoutActive;
    const data = split ? profile.data : undefined;
    const request = split ? profile.input?.req : req;
    if (!request || busyAction) return;
    if (split) {
      if (!exportReady || unsafe || badLayer || !data?.bundle.validation.valid || data.result_id !== splitResult?.result_id || data.plate_index !== plateIndex) return;
    } else if (sourceBusy || !model?.bundle?.validation.valid) return;
    const pending = writes.start();
    const valid = split ? profile.current() : sourceJobs.current();
    const current = () => pending() && valid();
    setBusyAction(true);
    try {
      let path:string|null = null;
      if (!install && plate && data) {
        const name = data.bundle.effective.preset_name.replace(/[<>:"/\\|?*]/g,'_');
        path = await pickSavePath(`${name}.json`,'json');
        if (!path || !current()) return;
        if (!/\.json$/i.test(path)) path += '.json';
      }
      const res = await writePreset((overwrite,confirmedPaths) => install
        ? installPreset(request,includeFilament,overwrite,data?.result_id,plateIndex,confirmedPaths)
        : exportPreset(request,!path,path,overwrite,data?.result_id,plateIndex), current,
      paths => ask(`${lang === 'vi' ? 'Ghi đè preset đã có?' : 'Replace the existing preset?'}\n${paths}`, {kind:'warning'}),
      install ? 'install' : 'json');
      if (res && current()) {
        const process = split ? data?.bundle : model?.bundle;
        const name = process?.preset.name ?? process?.effective.preset_name;
        if (res.ok && install && typeof name === 'string') {
          pushToast('ok',presetReceipt(name,lang),12000);
        } else {
          const message = res.ok && !install && lang === 'en' ? `Preset saved: ${res.paths[0] ?? path}` : res.message;
          pushToast(res.ok ? 'ok' : 'err', message);
        }
      }
    } catch (err) {
      if (current()) pushToast('err',plateErrorMessage(err,lang));
    } finally { setBusyAction(false); }
  };

  const handlePickCutPoint = useCallback(
    (p: [number, number, number], n?: [number, number, number]) => {
      const id = cutSeq.current++;
      const bmin = model?.mesh_summary.bbox_min ?? [0, 0, 0];
      const bmax = model?.mesh_summary.bbox_max ?? [0, 0, 0];
      const halfX = Math.max((bmax[0] - bmin[0]) / 2, 1);
      const halfY = Math.max((bmax[1] - bmin[1]) / 2, 1);
      const dx = Math.abs(p[0] - (bmin[0] + bmax[0]) / 2);
      const dy = Math.abs(p[1] - (bmin[1] + bmax[1]) / 2);
      // In a seam assembly a tap is normally a horizontal waist cut, even on a projecting belt.
      const withSeams = cutsRef.current.some(c => c.enabled && c.stroke_kind === 'seam');
      const lateral = !withSeams && (dx > halfX * 0.45 || dy > halfY * 0.45);
      // Cut across the limb: normal along the dominant lateral offset (surface normal as tiebreak).
      let axis: [number, number, number] = [0, 0, 1];
      if (lateral) {
        const byX = dx / halfX >= dy / halfY;
        axis = byX ? [1, 0, 0] : [0, 1, 0];
        if (n && Math.abs(Math.abs(n[0]) - Math.abs(n[1])) > 0.5) {
          axis = Math.abs(n[0]) > Math.abs(n[1]) ? [1, 0, 0] : [0, 1, 0];
        }
      }
      const radius = lateral ? Math.max(12, Math.min(halfX, halfY) * 0.25) : 20;
      mutateCuts((prev) => [
        ...prev,
        {
          id,
          label: `${COPY[lang].cutLabel.zone} #${id}`,
          origin: p,
          normal: axis,
          radius_mm: radius,
          joint: splitParams.joint,
          radial_clear: splitParams.radial_clear,
          axial_clear: splitParams.axial_clear,
          chamfer: splitParams.chamfer,
          min_wall: splitParams.min_wall,
          enabled: true,
        },
      ]);
      selectCut(id);
    },
    [model, lang, splitParams, mutateCuts, selectCut],
  );

  const handleSetTool = useCallback((next: ViewportTool) => {
    if (leavingDraft(next)) return;
    setTool(next);
    if (next !== 'orbit') setShowSplitView(false);
  }, [leavingDraft]);

  const handleRedoCuts = useCallback(() => {
    const r = redoRef.current;
    if (r.length === 0) return;
    const next = r[r.length - 1];
    syncHistory([...historyRef.current.slice(-49), cutsRef.current], r.slice(0, -1));
    cutsRef.current = next;
    setCutSpecs(next);
    setSelectedCutId((cur) => (next.some((c) => c.id === cur) ? cur : null));
    setSelectedPointIndex(null);
    setHiddenCutIds([]);
    invalidate();
    lastEditRef.current = null;
  }, [syncHistory, invalidate]);

  const handleUndoCuts = useCallback(() => {
    const h = historyRef.current;
    if (h.length === 0) return;
    const prev = h[h.length - 1];
    syncHistory(h.slice(0, -1), [...redoRef.current.slice(-19), cutsRef.current]);
    cutsRef.current = prev;
    setCutSpecs(prev);
    setSelectedCutId((cur) => (prev.some((c) => c.id === cur) ? cur : null));
    setSelectedPointIndex(null);
    setHiddenCutIds([]);
    invalidate();
    lastEditRef.current = null;
  }, [syncHistory, invalidate]);

  const handleClearCuts = useCallback(() => {
    mutateCuts(() => []);
    selectCut(null);
    setHiddenCutIds([]);
  }, [mutateCuts, selectCut]);

  const handleAddPlane = useCallback(() => {
    const id = cutSeq.current++;
    const bmin = model?.mesh_summary.bbox_min ?? [0, 0, 0];
    const bmax = model?.mesh_summary.bbox_max ?? [0, 0, 0];
    mutateCuts((prev) => [
      ...prev,
      {
        id,
        label: `${COPY[lang].cutLabel.plane} #${id}`,
        origin: [(bmin[0] + bmax[0]) / 2, (bmin[1] + bmax[1]) / 2, (bmin[2] + bmax[2]) / 2],
        normal: [0, 0, 1],
        radius_mm: null,
        joint: splitParams.joint,
        radial_clear: splitParams.radial_clear,
        axial_clear: splitParams.axial_clear,
        chamfer: splitParams.chamfer,
        min_wall: splitParams.min_wall,
        enabled: true,
      },
    ]);
    selectCut(id);
    setShowSplitView(false);
  }, [model, lang, splitParams, mutateCuts, selectCut]);

  const handleBrushStroke = useCallback(
    async (
      points: [number, number, number][],
      normals: [number, number, number][],
      viewDir: [number, number, number],
      closedContour: boolean | null = null,
      kind?: 'seam',
      strokes?: [number, number, number][][],
    ): Promise<boolean> => {
      const intent = strokeIntent(cutsRef.current, kind === 'seam' || tool === 'seam', closedContour);
      if (splitting) return false;
      const current = session.start();
      try {
        const spec = await strokeToCut(points, normals, viewDir, closedContour, intent, lang, strokes);
        const surface = spec.stroke_kind === 'seam';
        if (!current()) return false;
        const id = cutSeq.current++;
        mutateCuts((prev) => [
          ...prev,
          withSourceStroke({
            ...spec,
            id,
            label: surface ? spec.label : `${COPY[lang].cutLabel.brush} #${id}`,
            ...strokeGeometry(spec, points, normals),
            joint: spec.joint,
            radial_clear: splitParams.radial_clear,
            axial_clear: splitParams.axial_clear,
            chamfer: splitParams.chamfer,
            min_wall: splitParams.min_wall,
            enabled: true,
          }),
        ]);
        selectCut(id);
        if (surface) setTool('orbit');
        return true;
      } catch (err) {
        if (current()) reportFailure(err);
        return false;
      }
    },
    [lang, splitParams, mutateCuts, reportFailure, selectCut, tool, session, splitting],
  );

  const handleBrushTooShort = useCallback(() => {
    pushToast("err", COPY[lang].toast.strokeTooShort);
  }, [lang, pushToast]);

  const handleAutoSuggest = async (surface: boolean) => {
    if (draftActive || !model || splitting) return;
    const current = session.start();
    setSplitting(true);
    try {
      const cuts = await suggestCuts(surface);
      if (!current()) return;
      if (surface && cutMode(cuts) !== 'surface') { pushToast('info', t.workspace.noSeams); return; }
      cutSeq.current = Math.max(cutSeq.current, ...cuts.map(c => c.id + 1));
      mutateCuts(() => cuts.map(withSourceStroke));
      setHiddenCutIds([]);
      selectCut(cuts[0]?.id ?? null);
      setTool('orbit');
    } catch (err) {
      if (current()) pushToast('err', String(err));
    } finally {
      if (current()) setSplitting(false);
    }
  };

  const runPreview = async (byColor: boolean, isolateCutId?: number, resetBrims=false) => {
    if (!model || draftActive || splitting) return;
    const mode = cutMode(cutSpecs);
    if (!byColor && mode === 'empty') return;
    if (!byColor && mode === 'mixed') { pushToast('err', pt.mixed); return; }
    const surface = !byColor && mode === 'surface';
    const cuts = cutSpecs.filter(c => c.enabled).map(c => ({
      ...c, radial_clear: splitParams.radial_clear, axial_clear: splitParams.axial_clear,
      chamfer: splitParams.chamfer, min_wall: splitParams.min_wall,
    }));
    const current = session.start();
    const quality = surface && splitParams.arrange_plate;
    const seed:PlateProfile = {req:quality ? initialPlateRequest(req) : req,power,margin:requiredMargin(req)};
    const prior = resetBrims ? resetWideBrims(members) : members;
    const profiles = prior.length === cuts.length + 1 ? prior : Array<PlateProfile>(cuts.length + 1).fill(seed);
    const selectedId = plate?.placements[0].part_index;
    setSavedMembers(quality ? profiles : []);
    resetReview();
    setSplitResult(null);
    setShowSplitView(false);
    setResultIsSurface(false);
    setSplitting(true);
    try {
      const res:MultiSplitResponseDto = byColor ? await splitByColor({
        joint: splitParams.joint === 'square_auto' || splitParams.joint === 'square' ? 'tapered' : splitParams.joint,
        radial_clear: splitParams.radial_clear,
        axial_clear: splitParams.axial_clear,
        chamfer: splitParams.chamfer,
        min_wall: splitParams.min_wall,
        arrange_plate: splitParams.arrange_plate,
        small_patch_policy: smallPatchPolicy,
      }) : await splitMulti(cuts, splitParams.arrange_plate, lang, quality ? plateOptions(profiles) : undefined);
      if (!current()) return;
      const index = cuts.findIndex(c => c.id === isolateCutId);
      const owner = res.reports[index]?.peg_part;
      if (surface && owner != null) {
        setIsolatedPart(owner);
        setSelectedPartId(owner);
      }
      if (res.plates?.length) {
        const inherited = plateMembers(res.plates,profiles);
        const selected = Math.max(0,res.plates.findIndex(p => p.placements.some(m => m.part_index === (owner ?? selectedId))));
        const {req,power} = inherited[selected];
        if (canExport(res,cuts.length)) profile.select({result_id:res.result_id,plate_index:selected,smooth:false,req,power});
        setBedView(owner == null);
        if (reviewPresets.current) { pushToast('info',pt.resetProfiles); reviewPresets.current = false; }
      }
      setResultIsSurface(surface);
      setSplitResult(res);
      setShowSplitView(true);
      setTool('orbit');
      setExplodeMm(surface ? 30 : splitParams.arrange_plate ? 0 : 18);
      if (!canExport(res, surface ? cuts.length : 0)) pushToast('err', t.workspace.blocked);
    } catch (err) {
      if (current()) reportFailure(err);
    } finally {
      if (current()) setSplitting(false);
    }
  };

  const handleExportSplit = useCallback(
    async (launchSolidcraft: boolean) => {
      if (!splitResult || !exportReady) { pushToast('err', t.solidcraft.exportNeedsSplit); return; }
      if (unsafe) { pushToast('err',pt.clearance); return; }
      if (busyAction) return;
      const valid = session.current();
      const pending = writes.start();
      const current = () => pending() && valid();
      setBusyAction(true);
      try {
        let outPath: string | null = null;
        if (!launchSolidcraft && model) {
          const stem = model.file_name.replace(/\.[^.]+$/, "");
          outPath = await pickSavePath(`${stem}_split.3mf`, ["3mf", "stl"]);
          if (!outPath) return;
          if (!/\.[^./\\]+$/.test(outPath)) outPath += '.3mf';
        }
        if (!current()) return;
        const destinations = await splitDestinations(splitResult.result_id,outPath,plateIndex);
        if (!current()) return;
        const overwrite = await promptDestinations(destinations,lang,ask);
        if (!current() || overwrite === null) return;
        const res = await exportSplit(outPath, launchSolidcraft, !resultIsSurface && exportSmooth,
          splitResult.result_id,plateIndex,overwrite ? destinations.existing : []);
        if (!current()) return;
        if (res.ok) setExportedPaths(res.paths);
        const message = res.ok && !launchSolidcraft && lang === 'en' && res.paths.length
          ? `Saved ${res.paths.length} file${res.paths.length === 1 ? '' : 's'}: ${res.paths[0]}` : res.message;
        pushToast(res.ok ? 'ok' : 'err', message);
      } catch (err) {
        if (current()) pushToast('err',plateErrorMessage(err,lang));
      } finally { setBusyAction(false); }
    },
    [model, pushToast, exportSmooth, resultIsSurface, splitResult, exportReady, t, session, unsafe, pt.clearance, busyAction, writes, plateIndex, lang],
  );

  // Single-owner keyboard dispatcher (SolidCraft-aligned); see lib/shortcuts.ts.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || searchOpen) return;
      const el = e.target as HTMLElement | null;
      const intent = matchShortcut(
        {
          key: e.key,
          code: e.code,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          shiftKey: e.shiftKey,
          altKey: e.altKey,
          isComposing: e.isComposing,
          targetTag: el?.tagName,
          isContentEditable: el?.isContentEditable,
        },
        {
          hasModel: model != null,
          activeTab,
          tool,
          showSplit: showSplitView,
          hasSplitResult: splitResult != null,
          hasSelectedCut: !reviewing && selectedCutId != null,
          brushDraft,
        },
      );
      if (!intent) return;
      const brushActive = drawing && !showSplitView;
      if (intent.type !== "tab") e.preventDefault();
      switch (intent.type) {
        case 'search':
          setSearchOpen(true);
          break;
        case 'toggleVisibility':
          if (reviewing && selectedPartId !== null) togglePart(selectedPartId);
          else if (!reviewing && selectedCutId !== null) toggleCut(selectedCutId);
          break;
        case "open":
          void handleBrowse();
          break;
        case "exportSplit":
          if (splitResult) void handleExportSplit(false);
          else pushToast("err", COPY[lang].solidcraft.exportNeedsSplit);
          break;
        case "tab":
          navigate(intent.tab);
          break;
        case "camera":
          setCameraViewReq((r) => ({ view: intent.view, seq: (r?.seq ?? 0) + 1 }));
          break;
        case "wireframe":
          setWireframe((v) => !v);
          break;
        case "plate":
          setShowPlate((v) => !v);
          break;
        case "toggleView":
          if (splitResult && !draftActive) setShowSplitView((v) => !v);
          break;
        case "toggleCutEnabled":
          mutateCuts((prev) => prev.map((c) => (c.id === selectedCutId ? { ...c, enabled: !c.enabled } : c)));
          break;
        case "tool":
          handleSetTool(intent.tool);
          break;
        case "focusTransform":
          if (tool !== "orbit") handleSetTool("orbit");
          if (selectedCutId != null) setFocusTransformSeq((n) => n + 1);
          break;
        case "undo":
          handleUndoCuts();
          break;
        case "redo":
          handleRedoCuts();
          break;
        case "deleteCut":
          mutateCuts((prev) => prev.filter((c) => c.id !== selectedCutId));
          setSelectedCutId(null);
          break;
        case "escape":
          if (reviewing) { selectPart(null); setIsolatedPart(null); setHiddenPartIds([]); }
          else if (selectedPointIndex !== null) setSelectedPointIndex(null);
          else if (!brushActive) { setTool('orbit'); selectCut(null); }
          break;
        case "brush":
          setBrushActionReq((r) => ({ action: intent.action, seq: (r?.seq ?? 0) + 1 }));
          break;
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    model,
    activeTab,
    tool,
    showSplitView,
    splitResult,
    selectedCutId,
    brushDraft, drawing, draftActive, searchOpen, reviewing, selectedPartId, selectedPointIndex,
    togglePart, toggleCut, selectCut, selectPart, navigate,
    lang,
    handleBrowse,
    handleExportSplit,
    handleSetTool,
    handleUndoCuts,
    handleRedoCuts,
    mutateCuts,
    pushToast,
  ]);

  const handleRunSlicer = useCallback(async () => {
    if (!model || layoutActive || sourceBusy) return;
    const current = sourceJobs.current();
    setSlicing(true);
    try {
      const [metrics, cost] = await runSlicer(req, power);
      if (!current()) return;
      setModel((prev) => (prev ? { ...prev, slicer_metrics: metrics, cost } : prev));
      pushToast("ok", COPY[lang].toast.slicerDone);
    } catch (err) {
      pushToast("err", String(err));
    } finally {
      setSlicing(false);
    }
  }, [model, req, power, lang, pushToast, layoutActive, sourceBusy, sourceJobs]);

  const handleCostInputs = async (overrides: CostOverrides, nextBusiness: BusinessSettings) => {
    if (!model || (layoutActive ? !layout : sourceBusy)) return;
    const current = quoteJobs.start();
    const sameSource = sourceJobs.current();
    const samePlate = profile.current();
    const sharedChange = nextBusiness !== business;
    setMeasurements(prev => ({...prev, [quoteKey]:overrides}));
    setBusiness(nextBusiness);
    try {
      const quote = await setCostInputs(printReq, printPower, overrides, nextBusiness, layout?.result_id, plateIndex);
      if (!current()) return;
      if (samePlate() && (layoutActive || sharedChange)) profile.update({});
      if (sameSource() && (!layoutActive || sharedChange)) {
        const cost = layoutActive ? await computeCost(req, power, null) : quote;
        if (current() && sameSource()) setModel(prev => prev ? {...prev,cost} : prev);
      }
    } catch (err) {
      if (!current()) return;
      setMeasurements(prev => ({...prev, [quoteKey]:costOverrides}));
      setBusiness(business);
      pushToast('err', String(err));
    }
  };

  const handleRecordActual = useCallback(
    async (grams: number, hours: number) => {
      if (!model || layoutActive) return;
      const current = sourceJobs.current();
      try {
        const cost = await recordActual(req, power, grams, hours);
        if (current()) setModel((prev) => (prev ? { ...prev, cost } : prev));
        if (current()) {
          profile.update({});
          pushToast("ok", COPY[lang].cost.actualSaved);
        }
      } catch (err) {
        pushToast("err", String(err));
      }
    },
    [model, layoutActive, req, power, lang, pushToast, sourceJobs, profile.update],
  );

  const handleSavePrices = useCallback(
    async (prices: Record<string, number>) => {
      const current = sourceJobs.current();
      try {
        const res = await savePrices(prices);
        pushToast("ok", res.message);
        const refreshedEnv = await getEnvironment();
        setEnv(refreshedEnv);
        profile.update({});
        if (model && current()) {
          const cost = await computeCost(req, power, null);
          if (current()) setModel((prev) => (prev ? { ...prev, cost } : prev));
        }
      } catch (err) {
        pushToast("err", String(err));
      }
    },
    [model, req, power, pushToast, profile.update, sourceJobs],
  );

  const tabItems: { id: WorkflowTab; label: string; icon: React.ReactNode }[] = [
    { id: "analyze", label: t.tabs.analyze, icon: <Sparkles className="w-3.5 h-3.5" /> },
    { id: "preset", label: t.tabs.preset, icon: <Sliders className="w-3.5 h-3.5" /> },
    { id: "split", label: t.tabs.split, icon: <Scissors className="w-3.5 h-3.5" /> },
    { id: "cost", label: t.tabs.cost, icon: <Calculator className="w-3.5 h-3.5" /> },
    { id: "install", label: t.tabs.install, icon: <Settings2 className="w-3.5 h-3.5" /> },
  ];

  const modelHeightMm = model?.mesh_summary.bbox_mm[2];
  const splitActive = activeTab === 'split' && !!model;
  const draftAction = (action: BrushAction) => setBrushActionReq(req => ({action, seq: (req?.seq ?? 0) + 1}));

  const modelMinZ = model ? model.mesh_summary.bbox_min[2] : 0;


  return (
    <div className="studio-app flex flex-col h-screen w-screen overflow-hidden">
      <header className="studio-header">
        <div className="studio-file">
          <div className="studio-brand"><InvoraLogoMark className="w-8 h-auto shrink-0 text-black dark:text-white" /><span>{t.appName}</span></div>
          <button type="button" className="studio-open" onClick={handleBrowse}
            aria-label={model ? `${t.changeFile}: ${model.file_name}` : t.openFile} title={model?.file_name ?? t.openFile}>
            <FolderOpen/><span>{model?.file_name ?? t.openFile}</span>{model && <ChevronDown/>}
          </button>
        </div>
        <nav aria-label={t.workspace.chooseTab} className="studio-nav">
          {tabItems.map(tab => <button key={tab.id} type="button" title={tab.label} aria-label={tab.label}
            aria-current={activeTab === tab.id ? 'page' : undefined} onClick={() => navigate(tab.id)}>
            {tab.icon}<span>{tab.label}</span>
          </button>)}
        </nav>
        <div className="studio-controls">
          {update?.has_update && <button type="button" className="studio-update" onClick={() => navigate('install')}
            title={`${updateStatus} · v${update.latest_version}`} aria-label={updateStatus}><Download/></button>}
          <button type="button" onClick={() => setSearchOpen(true)} aria-label={t.solidcraft.shortcutsCard} title={t.solidcraft.shortcutsCard + ' (S)'}><Keyboard/></button>
          <button type="button" className="studio-locale" onClick={() => setLang(lang === 'vi' ? 'en' : 'vi')}
            aria-label={lang === 'vi' ? 'Switch to English' : 'Chuyển sang Tiếng Việt'} title={lang === 'vi' ? 'English' : 'Tiếng Việt'}>{lang.toUpperCase()}</button>
          <button type="button" aria-label={t.toggleTheme} title={t.toggleTheme} aria-pressed={theme === 'dark'}
            onClick={() => setTheme(prev => prev === 'light' ? 'dark' : 'light')}>{theme === 'light' ? <Moon/> : <Sun/>}</button>
        </div>
      </header>

      {/* Main Studio Body: 3D Viewport + Right Inspector */}
      <main className="studio-body flex-1 flex min-h-0 overflow-hidden">
        {/* Left/Center 3D Studio Viewport */}
        <div className="relative flex-1 flex min-w-0 min-h-0">
        <ErrorBoundary lang={lang} compact>
        <Viewport3D
          parts={model?.preview_parts ?? []}
          splitParts={splitResult?.preview_parts ?? null}
          printPlate={printPlate}
          showSplit={reviewing || (profileTab && layoutActive)}
          splitError={splitError}
          onClearSplitError={() => setSplitError(null)}
          onToggleSplitView={setShowSplitView}
          splitActive={splitActive}
          resultIsSurface={resultIsSurface}
          reports={splitResult?.reports}
          hiddenCutIds={hiddenCutIds}
          {...visibility}
          selectedPointIndex={selectedPointIndex}
          onSelectPoint={setSelectedPointIndex}
          onSelectPart={selectPart}
          onIsolatePart={id => { setJointFocusReq(null); setIsolatedPart(id); }}
          showJoints={reviewing && !printPlate && showJoints}
          jointFocusReq={reviewing ? jointFocusReq : null}
          pointMoveReq={pointMoveReq}
          onPointDragMm={setPointDragMm}
          joints={joints}
          explodeMm={reviewing && !printPlate ? explodeMm : 0}
          onExplodeChange={setExplodeMm}
          cutPlaneZ={null}
          cutSpecs={activeTab === "split" ? cutSpecs : []}
          selectedCutId={selectedCutId}
          tool={activeTab === "split" ? tool : "orbit"}
          onPickCutPoint={handlePickCutPoint}
          onSelectCut={selectCut}
          onUpdateCut={commitGesture}
          cameraViewReq={cameraViewReq}
          wireframe={wireframe}
          onToggleWireframe={() => setWireframe((v) => !v)}
          showPlate={!!printPlate || showPlate}
          onTogglePlate={() => setShowPlate((v) => !v)}
          brushActionReq={brushActionReq}
          onBrushDraftState={setBrushDraft}
          onBrushStroke={handleBrushStroke}
          onBrushTooShort={handleBrushTooShort}
          modelMinZ={modelMinZ}
          theme={theme}
          lang={lang}
          loading={loading}
        />
        </ErrorBoundary>
          {model && <CanvasTools lang={lang} tool={tool} editing={splitActive && !reviewing}
            busy={splitting || draftActive} onSetTool={handleSetTool} onAddPlane={handleAddPlane} onCamera={requestView}
            canUndo={draftActive ? brushDraft.canUndo : cutHistory.length > 0}
            canRedo={drawing && brushDraft.canRedo || !draftActive && redoCuts.length > 0}
            onUndo={draftActive ? () => draftAction('undo') : handleUndoCuts}
            onRedo={drawing && brushDraft.canRedo ? () => draftAction('redo') : handleRedoCuts}/>}

          {/* Welcome Empty State: sibling of the viewport so a WebGL/viewport failure never hides it */}
          {!model && !loading && (
            <div className="absolute inset-0 flex items-center justify-center p-6 pointer-events-none">
              <div
                className="pointer-events-auto w-full max-w-md p-6 rounded-2xl border shadow-xl text-center space-y-5 transition-transform duration-150"
                style={{
                  background: "var(--studio-surface)",
                  borderColor: dragOver ? "var(--studio-accent)" : "var(--studio-border)",
                  transform: dragOver ? "scale(1.015)" : "scale(1)",
                }}
              >
                <div
                  className="mx-auto w-12 h-12 rounded-2xl flex items-center justify-center"
                  style={{
                    background: "var(--studio-accent-soft)",
                    color: "var(--studio-accent)",
                  }}
                >
                  <Upload className="w-5 h-5" />
                </div>

                <div className="space-y-1.5">
                  <h1 className="font-display text-lg font-semibold" style={{ color: "var(--studio-ink)" }}>
                    {t.dropTitle}
                  </h1>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-secondary)" }}>
                    {t.dropSubtitle}
                  </p>
                </div>

                <StudioButton variant="primary" className="w-full py-2.5" onClick={handleBrowse}>
                  <FolderOpen className="w-4 h-4" />
                  {t.browseBtn}
                </StudioButton>

                {env && env.samples.length > 0 && (
                  <div className="pt-3 border-t space-y-2 text-left" style={{ borderColor: "var(--studio-border)" }}>
                    <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
                      {t.quickSamples}
                    </div>
                    <div className="grid grid-cols-1 gap-1.5 max-h-36 overflow-y-auto studio-scroll">
                      {env.samples.slice(0, 4).map((s) => (
                        <button
                          key={s.path}
                          type="button"
                          onClick={() => void handleOpenPath(s.path)}
                          className="studio-btn flex items-center justify-between gap-2 px-3 py-2 rounded-lg border text-xs text-left"
                          style={{
                            background: "var(--studio-well)",
                            borderColor: "var(--studio-border)",
                            color: "var(--studio-ink)",
                          }}
                        >
                          <span className="flex items-center gap-2 min-w-0">
                            <FileBox className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--studio-accent)" }} />
                            <span className="truncate font-medium">{s.name}</span>
                          </span>
                          <span className="font-mono-num text-[11px] shrink-0" style={{ color: "var(--studio-ink-muted)" }}>
                            {s.size_mb} MB
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Right Studio Inspector */}
        {splitActive && collapsed ? (
          <button className="studio-restore" title={t.workspace.openPanel} aria-label={t.workspace.openPanel}
            type="button" onClick={() => setCollapsed(false)}><PanelRightOpen size={18}/></button>
        ) : <aside className={`studio-inspector${splitActive ? ' inspector-split' : ''}`}>
          <div className={splitActive ? 'flex flex-1 flex-col min-h-0' : 'flex-1 overflow-y-auto studio-scroll p-4'}>
            {model && profileTab && splitResult && exportReady && <PrintBasis lang={lang} active={layoutActive}
              plateLabel={plateLabel} data={layout} busy={profile.busy} error={profileError} onRetry={() => profile.update({})} onSelect={selectBasis}/>}
            {profileTab && layoutActive && unsafe && <p role="alert" className="mb-3 text-sm" style={{color:'var(--studio-warn)'}}>
              {pt.clearance} <button className="underline" onClick={() => { setShowSplitView(true); navigate('split'); }}>{pt.bed}</button>
            </p>}
            {activeTab === "install" ? (
              <InstallTab
                env={env}
                lang={lang}
                onRevealPath={(p) => void revealPath(p)}
                updater={updater}
                updateState={updateState}
                restartBlocked={loading || splitting || slicing || busyAction || profile.busy || sourceBusy}
                desktop={isTauriRuntime()}
              />
            ) : !model ? (
              <div className="h-full flex flex-col items-center justify-center text-center px-2 space-y-4">
                <div
                  className="w-10 h-10 rounded-xl flex items-center justify-center"
                  style={{ background: "var(--studio-well)", color: "var(--studio-ink-muted)" }}
                >
                  {tabItems.find((x) => x.id === activeTab)?.icon ?? <FileBox className="w-5 h-5" />}
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold" style={{ color: "var(--studio-ink)" }}>
                    {t.noFile}
                  </div>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
                    {t.emptyGuide[activeTab] || t.dropSubtitle}
                  </p>
                </div>
                <StudioButton variant="primary" className="w-full py-2" onClick={handleBrowse}>
                  <FolderOpen className="w-4 h-4" />
                  {t.browseBtn}
                </StudioButton>
                {env && env.samples.length > 0 && (
                  <div className="w-full space-y-1.5 text-left">
                    <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
                      {t.quickSamples}
                    </div>
                    {env.samples.slice(0, 3).map((s) => (
                      <button
                        key={s.path}
                        type="button"
                        onClick={() => void handleOpenPath(s.path)}
                        className="studio-btn w-full flex items-center justify-between gap-2 px-3 py-2 rounded-lg border text-xs text-left"
                        style={{
                          background: "var(--studio-well)",
                          borderColor: "var(--studio-border)",
                          color: "var(--studio-ink)",
                        }}
                      >
                        <span className="truncate font-medium">{s.name}</span>
                        <span className="font-mono-num text-[11px] shrink-0" style={{ color: "var(--studio-ink-muted)" }}>
                          {s.size_mb} MB
                        </span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            ) : activeTab === "analyze" ? (
              (layoutActive ? !layout : sourceBusy) ? null : <AnalyzeTab model={printModel!} lang={lang} onNavigate={navigate} />
            ) : activeTab === "preset" ? (
              <PresetTab
                key={layoutActive ? `${profile.input?.result_id}:${plateIndex}` : 'source'}
                printPlate={layoutActive && !!plate}
                req={printReq}
                bundle={layoutActive ? layout?.bundle ?? null : model.bundle}
                bundleError={layoutActive ? null : model.bundle_error}
                catalog={env?.catalog ?? []}
                crealityInstalled={env?.creality.installed ?? false}
                lang={lang}
                busy={presetBusy}
                onUpdateReq={(p) => void handleUpdateReq(p)}
                onInstall={(inc) => void handlePreset(true,inc)}
                onExport={() => void handlePreset(false)}
              />
            ) : activeTab === "split" ? (
              <SplitTab
                params={splitParams}
                cuts={cutSpecs}
                selectedCutId={selectedCutId}
                tool={tool}
                modelBounds={{ min: model.mesh_summary.bbox_min, max: model.mesh_summary.bbox_max }}
                canUndo={cutHistory.length > 0}
                result={splitResult}
                exportedPaths={exportedPaths}
                onResetBrims={splitError?.code === 'plate' && savedMembers.some(m => m.margin > 10)
                  ? () => void runPreview(false,undefined,true) : undefined}
                plateUI={plate && profile.input ? {
                  index:plateIndex,bed:bedView,unsafe,req:profile.input.req,
                  installed:!!env?.creality.installed,ready:!busyAction && !badLayer && !!profile.data?.bundle.validation.valid,
                  material:env?.catalog.find(c => c.material === profile.input?.req.material)?.name,
                  data:profile.data,error:profileError,onChoose:choosePlate,
                  onOptimize:() => void runPreview(false),
                  onWrite:() => void handlePreset(!!env?.creality.installed,false,true),
                } : undefined}
                splitting={splitting}
                splitError={splitError}
                focusedReportIndex={jointFocusReq?.reportIndex ?? null}
                analyzingResult={profile.busy}
                onAnalyzeResult={() => { selectBasis(true); navigate('preset'); }}
                colorCount={model.color_count}
                smallPatchPolicy={smallPatchPolicy}
                onChangeSmallPatchPolicy={policy => { invalidate(); setSmallPatchPolicy(policy); }}
                onSplitByColor={() => void runPreview(true)}
                lang={lang}
                onUpdateParams={patch => setSplitParams(editFit(splitParams, prev => ({ ...prev, ...patch }), invalidate))}
                onCollapse={() => setCollapsed(true)}
                showSplit={reviewing}
                onToggleSplitView={setShowSplitView}
                draftActive={draftActive}
                canExport={exportReady}
                resultIsSurface={resultIsSurface}
                hiddenCutIds={hiddenCutIds}
                onToggleCutVisibility={toggleCut}
                selectedPointIndex={selectedPointIndex}
                onSelectPoint={setSelectedPointIndex}
                pointDragMm={pointDragMm}
                initialStroke={sourceStroke(cutSpecs.find(c => c.id === selectedCutId))}
                onMovePoint={deltaMm => setPointMoveReq(r => ({deltaMm, seq: (r?.seq ?? 0) + 1}))}
                isolatedPart={isolatedPart}
                onIsolatePart={id => {
                  setIsolatedPart(id);
                  setHiddenPartIds([]);
                  selectPart(id);
                  requestView('fit');
                }}
                hiddenPartIds={hiddenPartIds}
                onTogglePartVisibility={togglePart}
                selectedPartId={selectedPartId}
                onSelectPart={selectPart}
                onFocusJoint={focusJoint}
                showJoints={showJoints}
                onShowJoints={setShowJoints}
                explodeMm={explodeMm}
                onExplodeChange={mm => { if (bedView) showAll(); setBedView(false); setExplodeMm(mm); }}
                onShowAll={showAll}
                onSetTool={handleSetTool}
                onAddPlane={handleAddPlane}
                onUndo={handleUndoCuts}
                canRedo={redoCuts.length > 0}
                onRedo={handleRedoCuts}
                focusTransformSeq={focusTransformSeq}
                onClearCuts={handleClearCuts}
                onAutoSuggest={handleAutoSuggest}
                onSelectCut={selectCut}
                onUpdateCut={(id, patch) =>
                  mutateCuts(prev => prev.map(c => c.id === id ? { ...c, ...patch } : c), patch.stroke ? undefined : id)
                }
                onRemoveCut={(id) => {
                  mutateCuts((prev) => prev.filter((c) => c.id !== id));
                  setSelectedCutId((cur) => (cur === id ? null : cur));
                }}
                onRunMultiSplit={id => void runPreview(false, id)}
                exportSmooth={exportSmooth}
                onChangeExportSmooth={v => { writes.invalidate(); profile.clear(); setExportSmooth(v); }}
                onExport3mf={() => void handleExportSplit(false)}
                onOpenSolidcraft={() => void handleExportSplit(true)}
              />
            ) : (
              <CostTab
                key={quoteScope}
                splitBasis={layoutActive}
                refreshing={layoutActive ? !layout : sourceBusy}
                quoteError={layoutActive ? profileError : model.bundle_error}
                onEditPreset={() => navigate('preset')}
                cost={printModel!.cost}
                req={printReq}
                power={printPower}
                catalog={env?.catalog ?? []}
                evnEffective={env?.evn_effective ?? ""}
                slicerName={env?.slicer_name ?? null}
                slicing={slicing}
                lang={lang}
                onUpdateReq={(p) => void handleUpdateReq(p)}
                onUpdatePower={(p) => void handleUpdatePower(p)}
                onRunSlicer={() => void handleRunSlicer()}
                onSavePrices={(p) => void handleSavePrices(p)}
                overrides={costOverrides}
                business={business}
                onChangeInputs={(o, b) => void handleCostInputs(o, b)}
                onRecordActual={(g, h) => void handleRecordActual(g, h)}
              />
            )}
          </div>
        </aside>}
      </main>
      <footer className="studio-footer">
        <span className="mouse-hints"><Mouse size={15}/>{t.viewport.hint}</span>
        {model && !(profileTab && layoutActive && !layout) && <>
          <span className="triangle-label">{(profileTab && layout ? layout.mesh_summary.total_triangles : model.mesh_summary.total_triangles).toLocaleString(lang)} {t.analyze.triangles.toLowerCase()}</span>
          {!(profileTab && layoutActive) && <span className="height-label">{t.workspace.height} {modelHeightMm?.toLocaleString(lang, {maximumFractionDigits: 2})} mm</span>}
        </>}
        <span className="printer-label"><Printer size={15}/>{printReq.printer} · {printReq.nozzle} mm</span>
        <span>{!isTauriRuntime() ? t.workspace.demo : printPlate ? plateLabel : reviewing ? t.workspace.preview : profileTab && layoutActive ? t.preset.assembly : model ? t.workspace.original : t.noFile}</span>
      </footer>
      {searchOpen && <ShortcutSearch lang={lang} onClose={() => setSearchOpen(false)}/>}
      <ToastStack
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((item) => item.id !== id))}
      />
    </div>
  );
}
