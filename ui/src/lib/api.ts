import { DEFAULT_BUSINESS_SETTINGS, DEFAULT_COST_OVERRIDES } from "./types.ts";
import type { StrokeIntent } from './splitSession';
import type { Destinations } from './plateLayout';
import { Channel, invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import type {
  ActionOutcomeDto,
  AnalysisReport,
  ColorSplitRequestDto,
  ColorSplitResponseDto,
  BusinessSettings,
  CostBreakdown,
  CostOverrides,
  CutSpecDto,
  EnvironmentDto,
  GeneratedPresetBundle,
  Lang,
  LoadModelResponse,
  SplitAnalysisDto,
  MultiSplitResponseDto,
  PlateOptions,
  PowerSettings,
  PresetRequest,
  PreviewPartDto,
  SlicerMetrics,
  SplitRequestDto,
  SplitResponseDto,
  UpdateInfoDto,
  UpdateProgress,
  UpdateResult,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getInitialFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("get_initial_file");
}

export async function pickModelFile(): Promise<string | null> {
  if (!isTauriRuntime()) return "demo://Goku+bust.3mf";
  const selected = await openDialog({
    multiple: false,
    filters: [{ name: "3D Models", extensions: ["3mf", "stl", "obj"] }],
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSavePath(
  defaultName: string,
  ext: string | string[],
): Promise<string | null> {
  if (!isTauriRuntime()) return defaultName;
  const exts = Array.isArray(ext) ? ext : [ext];
  const selected = await saveDialog({
    defaultPath: defaultName,
    filters: exts.map((e) => ({ name: e.toUpperCase(), extensions: [e] })),
  });
  return selected ?? null;
}

export async function getEnvironment(): Promise<EnvironmentDto> {
  if (!isTauriRuntime()) return MOCK_ENV;
  return invoke<EnvironmentDto>("get_environment");
}

// One increasing sequence orders edits, jobs and reloads even if IPC arrives out of order.
let revision = 0;
let modelId = 0;
let latestLoad = 0;
let analysisId = 0;
let analyzedResultId: number | null = null;
let analyzedPlate = 0;
const nextRevision = () => {
  analyzedResultId = null;
  return (revision = Math.max(Date.now() * 1000, revision + 1));
};
const staleResult = () => new Error("Mô hình hoặc thiết lập đã thay đổi. Vui lòng thử lại.");

export async function invalidateSplit(): Promise<void> {
  const requestId = nextRevision();
  if (isTauriRuntime()) await invoke("invalidate_split_cmd", { requestId });
}

function currentSplit<T extends { result_id: number }>(result: T): T {
  if (result.result_id !== revision) throw staleResult();
  return result;
}

function requireDesktop(): never {
  throw new Error("Đường tách bề mặt cần ứng dụng Invora trên máy tính.");
}

// The native packet carries exact triangle arrays as little-endian f32, followed by
// [response, buffer lengths] JSON and a u32 byte count. Avoid millions of JSON numbers.
function previewPacket<T extends { preview_parts: PreviewPartDto[] }>(packet: ArrayBuffer): T {
  const end = packet.byteLength - 4;
  const start = end - new DataView(packet).getUint32(end, true);
  const [response, sizes]: [T, number[][]] = JSON.parse(
    new TextDecoder().decode(new Uint8Array(packet, start, end - start)),
  );
  let offset = 0;
  const read = (length: number) => {
    const data = new Float32Array(packet, offset, length);
    offset += length * 4;
    return data;
  };
  response.preview_parts.forEach((part, i) => {
    const [positions, normals, colors] = sizes[i];
    part.positions = read(positions);
    part.normals = normals ? read(normals) : null;
    part.vertex_colors = colors ? read(colors) : null;
  });
  if (offset !== start) throw new Error("Dữ liệu xem trước không hợp lệ.");
  return response;
}

export async function loadModel(
  path: string,
  req: PresetRequest,
  power: PowerSettings,
): Promise<LoadModelResponse> {
  const requestId = latestLoad = nextRevision();
  if (!isTauriRuntime()) {
    demoOverrides.clear();
    demoBusiness = { ...demoBusiness, market_price_vnd: null };
  }
  const result = isTauriRuntime()
    ? previewPacket<LoadModelResponse>(await invoke<ArrayBuffer>("load_model", { path, req, power, requestId }))
    : buildMockLoadResponse(path, req, power);
  if (requestId !== latestLoad) throw staleResult();
  modelId = requestId;
  return result;
}

function presetTarget(resultId?: number | null, plateIndex = 0) {
  if (resultId == null) return null;
  if (resultId !== revision || resultId !== analyzedResultId || plateIndex !== analyzedPlate) throw staleResult();
  return { result_id: resultId, plate_index: plateIndex, analysis_id: analysisId };
}

export async function analyzeSplit(
  resultId: number, req: PresetRequest, power: PowerSettings, smooth: boolean, plateIndex = 0,
): Promise<SplitAnalysisDto> {
  if (resultId !== revision) throw staleResult();
  if (!isTauriRuntime()) requireDesktop();
  analyzedResultId = null;
  const target = { result_id: resultId, plate_index: plateIndex, analysis_id: ++analysisId };
  const data = await invoke<SplitAnalysisDto>('analyze_split_cmd', { target, req, power, smooth });
  if (target.analysis_id !== analysisId || data.result_id !== revision || data.plate_index !== plateIndex) throw staleResult();
  analyzedPlate = plateIndex;
  analyzedResultId = resultId;
  return data;
}

/** Use the analyzed geometry, not the file extension, to decide whether a preset is available. */
export async function refreshSource(model: LoadModelResponse, req: PresetRequest, power: PowerSettings) {
  if (model.analysis) return generatePreset(req, power);
  return [null, await computeCost(req, power, null), null] as const;
}

type PresetResponse = [GeneratedPresetBundle, CostBreakdown, (AnalysisReport | null)?];
export async function generatePreset(
  req: PresetRequest,
  power: PowerSettings,
  resultId?: number | null,
  plateIndex = 0,
): Promise<PresetResponse> {
  const target = presetTarget(resultId, plateIndex);
  if (!isTauriRuntime()) {
    const r = buildMockLoadResponse("Goku+bust.3mf", req, power);
    return [r.bundle!, r.cost];
  }
  const response = await invoke<PresetResponse>("generate_preset_cmd", { modelId, req, power, target });
  if (target && (target.analysis_id !== analysisId || target.result_id !== revision)) throw staleResult();
  return response;
}

export async function exportPreset(
  req: PresetRequest,
  nextToFile: boolean,
  customPath: string | null,
  overwrite: boolean,
  resultId?: number | null,
  plateIndex = 0,
): Promise<ActionOutcomeDto> {
  const target = presetTarget(resultId, plateIndex);
  if (!isTauriRuntime()) {
    return { ok: true, message: "Demo mode: exported preset JSON.", paths: [] };
  }
  return invoke<ActionOutcomeDto>("export_preset_cmd", {
    req,
    nextToFile,
    customPath,
    overwrite,
    target,
  });
}

export async function installPreset(
  req: PresetRequest,
  includeFilament: boolean,
  overwrite: boolean,
  resultId?: number | null,
  plateIndex = 0,
  confirmedPaths: string[] = [],
): Promise<ActionOutcomeDto> {
  const target = presetTarget(resultId, plateIndex);
  if (!isTauriRuntime()) {
    return {
      ok: true,
      message: "Demo mode: installed preset into Creality Print 7.3.",
      paths: [],
    };
  }
  return invoke<ActionOutcomeDto>("install_preset_cmd", {
    req,
    includeFilament,
    overwrite: overwrite && confirmedPaths.length > 0,
    confirmedPaths: overwrite ? confirmedPaths : [],
    target,
  });
}

export async function splitModel(params: SplitRequestDto): Promise<SplitResponseDto> {
  const requestId = nextRevision();
  if (!isTauriRuntime()) return buildMockSplitResponse(params);
  return currentSplit(await invoke<SplitResponseDto>("split_model_cmd", { params, requestId, modelId }));
}

export async function suggestCuts(surface = false): Promise<CutSpecDto[]> {
  if (!isTauriRuntime()) {
    if (surface) requireDesktop();
    const base = { joint: "square_auto" as const, radial_clear: 0.2, axial_clear: 0.25, chamfer: 0.6, min_wall: 1.6, enabled: true };
    return [
      { ...base, id: 1, label: "Cổ", origin: [0, 0, 108], normal: [0, 0, 1], radius_mm: null },
      { ...base, id: 2, label: "Vai trái", origin: [-38, 0, 90], normal: [1, 0, 0], radius_mm: 20 },
      { ...base, id: 3, label: "Vai phải", origin: [38, 0, 90], normal: [1, 0, 0], radius_mm: 20 },
    ];
  }
  const before = revision;
  const cuts = await invoke<CutSpecDto[]>("suggest_cuts_cmd", { surface, modelId });
  if (before !== revision) throw staleResult();
  return cuts;
}

const seamErrors = {
  duplicate: {
    vi: 'Hai đường tách trùng nhau. Xóa hoặc tắt một trong hai đường màu đỏ.',
    en: 'These seams overlap exactly. Remove or disable one of the highlighted seams.',
  },
  damage: {
    vi: 'Đường tách đi qua chốt hoặc lỗ đã tạo. Dời đường màu đỏ ra xa khớp.',
    en: 'The seam damages an existing peg or socket. Move the highlighted seam away from the joint.',
  },
  joint: {
    vi: 'Không đủ chỗ cho chốt và thành lỗ an toàn. Dời đường màu đỏ sang vùng dày hơn hoặc chỉnh trục lắp.',
    en: 'The joint cannot fit with a safe wall. Move the highlighted seam to a thicker area or adjust the insertion axis.',
  },
  loop: {
    vi: 'Vòng tách không xác định được một phần riêng. Khép vòng quanh đúng một phần và tránh tự cắt.',
    en: 'The seam does not isolate a single part. Close the loop around one part without crossing it.',
  },
  assembly: {
    vi: 'Các phần va vào nhau khi lắp. Chỉnh trục lắp hoặc vị trí đường màu đỏ.',
    en: 'Parts collide during assembly. Adjust the insertion axis or move the highlighted seam.',
  },
};

const plateErrorsVi:Record<string,string> = {
  'Invalid parts, bed, margins or preset groups': 'Kiểm tra lại các phần, kích thước bàn, lề và nhóm preset.',
  'Invalid allowances or preset groups': 'Kiểm tra lại khoảng hở và nhóm preset.',
  'Invalid joint ownership': 'Không xác định được phần chứa chốt và lỗ. Hãy kiểm tra lại đường cắt.',
  'Invalid brim width': 'Độ rộng brim không hợp lệ. Hãy chỉnh lại preset.',
  'Brim exceeds reserved space': 'Brim vượt lề bàn. Hãy tối ưu lại trước khi xuất hoặc cài preset.',
};

export function plateErrorMessage(error:unknown, lang:Lang) {
  const raw = error instanceof Error ? error.message : String(error);
  if (!raw.startsWith('PLATE_FIT:')) return raw;
  const detail = raw.slice('PLATE_FIT:'.length).trim();
  if (detail === 'unsafe_head') return lang === 'vi'
    ? 'Không thể dựng đầu an toàn với cổ hướng xuống. Chỉnh đường cắt cổ hoặc tắt xếp bàn để tự đặt hướng trong phần mềm cắt lớp.'
    : 'The head cannot stand safely neck-down. Adjust the neck cut or turn off arrangement to orient it in your slicer.';
  if (detail === 'Invalid layer height for nozzle') return lang === 'vi'
    ? 'Chọn Auto hoặc chiều cao lớp không quá 80% đường kính đầu phun.'
    : 'Choose Auto or a layer height no greater than 80% of the nozzle diameter.';
  if (detail === 'Purge tower not reserved') return lang === 'vi'
    ? 'Bàn chưa chừa chỗ cho tháp xả. Chọn một vật liệu hoặc xếp lại trong phần mềm cắt lớp.'
    : 'No space reserved for a purge tower. Use one material or rearrange in the slicer.';
  if (detail === 'Missing Creality base preset') return lang === 'vi'
    ? 'Thiếu preset gốc của Creality. Chọn đầu phun và chiều cao lớp đã cài hoặc xuất JSON trong mục Preset.'
    : 'Creality base preset not found. Choose an installed nozzle and layer combination or save JSON in Presets.';
  if (Object.hasOwn(plateErrorsVi,detail)) return lang === 'vi' ? plateErrorsVi[detail] : detail;
  const name = detail.replace(/: (no stable pose fits; split smaller or adjust orientation|placement outside reserved space)$/, '');
  return lang === 'vi'
    ? `${name} — Không thể xếp an toàn. Hãy tách nhỏ, chỉnh hướng hoặc giảm brim.`
    : `${name} — No safe placement. Split the part, change its orientation or reduce brim width.`;
}

export class SplitError extends Error {
  code: string;
  cutIds: number[];

  constructor(message: string, code: string, cutIds: number[]) {
    super(message);
    this.name = 'SplitError';
    this.code = code;
    this.cutIds = cutIds;
  }

  static from(error: unknown, lang: Lang): SplitError {
    const raw = error instanceof Error ? error.message : String(error);
    if (raw.startsWith('PLATE_FIT:')) return new SplitError(plateErrorMessage(raw,lang),'plate',[]);
    if (raw.startsWith('No cut succeeded')) return new SplitError(lang === 'vi'
      ? 'Chưa tách được phần nào. Vẽ ngang vùng dày hơn để có chỗ đặt khớp.'
      : 'No parts were split. Draw across a thicker area to fit the joint.', 'split', []);
    const match = /^seam:(\d+(?:,\d+)*)?:(loop|joint|damage|assembly):/.exec(raw);
    if (!match) {
      const vi: Record<string, string> = {
        'Part exceeds build volume': 'Có phần vượt kích thước bàn in. Tách phần này thành các phần nhỏ hơn.',
        'Parts do not fit the plate; export assembled and use multiple plates': 'Không đủ chỗ trên bàn in. Tắt xếp bàn khi xuất và chia ra nhiều bàn trong phần mềm cắt lớp.',
        'Repair or orient the solid before cutting seams': 'Hãy sửa lưới hoặc hướng mặt trước khi tách.',
      };
      return new SplitError(lang === 'vi' && Object.hasOwn(vi, raw) ? vi[raw] : raw, 'split', []);
    }
    const ids = match[1] ? match[1].split(',').map(Number) : [];
    if (raw.includes(':loop:Local plane')) return new SplitError(lang === 'vi'
      ? 'Chưa xác định được một vòng cắt duy nhất. Dời tâm mặt phẳng hoặc chỉnh bán kính ở vùng muốn cắt.'
      : 'No unique local section found. Move the plane origin or adjust its radius around the desired cut.', 'loop', ids);
    if (raw.includes('Stroke is ambiguous')) return new SplitError(lang === 'vi'
      ? 'Có nhiều vòng gần nét vẽ. Xoay mô hình để chỉ vẽ trên phần muốn tách.'
      : 'Several loops match this stroke. Rotate the model and draw only on the intended part.', 'loop', ids);
    if (raw.includes('repair the source mesh') || raw.includes('non-manifold')) return new SplitError(lang === 'vi'
      ? 'Lưới bị hở hoặc chồng mặt tại đường cắt. Sửa lưới rồi thử lại.'
      : 'The mesh is open or non-manifold at the cut. Repair it and try again.', 'loop', ids);
    if (raw.includes('Trace around the joint')) return new SplitError(lang === 'vi'
      ? 'Để khép vòng thủ công, hãy đặt điểm cả ở mặt sau. Hoặc kéo một nét ngang mặt trước để tự khép.'
      : 'Place points around the back for a manual loop, or drag across the front for automatic closure.', 'loop', ids);
    if (raw.endsWith('Select one connected solid') || raw.endsWith('Select one connected body')) return new SplitError(lang === 'vi'
      ? 'Có chi tiết rời không chạm thân. Hãy mở riêng mô hình cần cắt.'
      : 'A separate object does not touch the body. Open just the model to cut.', 'loop', ids);
    if (raw.endsWith('A detail crosses the seam')) return new SplitError(lang === 'vi'
      ? 'Đường cắt đi qua chi tiết gắn trên thân. Dời nét vẽ lên hoặc xuống một chút.'
      : 'An attached detail crosses this cut. Move the stroke slightly up or down.', 'loop', ids);
    if (!ids.length && match[2] === 'loop') return new SplitError(lang === 'vi'
      ? 'Chưa xác định được vòng cắt. Hãy kéo một nét dài hơn ngang cùng một vùng trên mô hình.'
      : 'Could not find one loop. Draw a longer stroke across the same part of the model.', 'loop', ids);
    const code = raw.endsWith(':Duplicate seam') ? 'duplicate' : match[2] as keyof typeof seamErrors;
    return new SplitError(seamErrors[code][lang], code, ids);
  }
}

export async function strokeToCut(
  points: [number, number, number][],
  normals: [number, number, number][],
  viewDir: [number, number, number],
  closedContour: boolean | null = null,
  intent: StrokeIntent = 'legacy',
  lang: Lang = 'vi',
  strokes?: [number, number, number][][],
): Promise<CutSpecDto> {
  if (!isTauriRuntime()) {
    if (intent === 'exact' || intent === 'complete') requireDesktop();
    const c = points.reduce((a, p) => [a[0] + p[0], a[1] + p[1], a[2] + p[2]], [0, 0, 0]).map((v) => v / points.length);
    return {
      id: 0,
      label: "Nét vẽ",
      origin: [c[0], c[1], c[2]],
      normal: [0, 0, 1],
      radius_mm: 20,
      joint: "square_auto",
      radial_clear: 0.2,
      axial_clear: 0.25,
      chamfer: 0.6,
      min_wall: 1.6,
      enabled: true,
      closed_contour: closedContour ?? false,
      stroke_kind: closedContour ? "patch" : "ring",
    };
  }
  const before = revision;
  const cut = await invoke<CutSpecDto>("stroke_to_cut_cmd", { points, normals, viewDir, closedContour, intent, modelId, strokes })
    .catch(err => { throw SplitError.from(err, lang); });
  if (before !== revision) throw staleResult();
  return cut;
}

export async function splitByColor(params: ColorSplitRequestDto): Promise<ColorSplitResponseDto> {
  const requestId = nextRevision();
  if (!isTauriRuntime()) {
    const parts = Array.from({ length: 2 }, (_, i) => ({
      name: `Color_${i + 1}`,
      is_part_b: i > 0,
      part_index: i,
      explode_dir: [0, 0, i === 0 ? -1 : 1] as [number, number, number],
      triangle_count: 1000,
      positions: makeDemoBox(0, 0, i * 80, i * 80 + 80, 36, 26),
      bbox_min: [-36, -26, i * 80] as [number, number, number],
      bbox_max: [36, 26, i * 80 + 80] as [number, number, number],
      color_hex: i === 0 ? "#e6a23c" : "#3c8de6",
    }));
    return {
      part_count: 2,
      result_id: requestId,
      color_count: 2,
      merged_patch_count: 0,
      unjointed_patch_count: 0,
      all_watertight: true,
      warnings: [],
      reports: [],
      preview_parts: parts,
    };
  }
  return currentSplit(await invoke<ColorSplitResponseDto>("split_by_color_cmd", { params, requestId, modelId }));
}

export async function splitMulti(
  cuts: CutSpecDto[],
  arrangePlate: boolean,
  lang: Lang = 'vi',
  plateOptions?: PlateOptions,
): Promise<MultiSplitResponseDto> {
  const requestId = nextRevision();
  if (!isTauriRuntime()) {
    if (cuts.some((cut) => cut.enabled && cut.stroke_kind === "seam")) requireDesktop();
    const n = cuts.filter((c) => c.enabled).length;
    const zs = [0, ...cuts.filter((c) => c.enabled).map((c) => c.origin[2]).sort((a, b) => a - b), 159];
    return {
      result_id: requestId,
      part_count: n + 1,
      all_watertight: true,
      warnings: [],
      reports: cuts
        .filter((c) => c.enabled)
        .map((c, i) => ({
          plane_origin: c.origin,
          plane_normal: c.normal,
          cap_area_mm2: 1200,
          joints: [{ id: i, center: c.origin, radius_mm: 6, depth_mm: 9, wall_mm: 5, kind: c.joint }],
          min_wall_ok: true,
          warnings: [],
          watertight_a: true,
          watertight_b: true,
          orig_volume_mm3: 254300,
          vol_a_mm3: 127000,
          vol_b_mm3: 127300,
          volume_error_pct: 0.001,
          min_measured_wall_mm: 5,
          cap_gap_mm: 0.001,
          measured_radial_clear_mm: c.joint === "square_auto" ? 0.15 : c.radial_clear,
          measured_axial_clear_mm: c.axial_clear,
          interlock_depth_mm: 9,
        })),
      preview_parts: Array.from({ length: n + 1 }, (_, i) => ({
        name: `Part_${i + 1}`,
        is_part_b: i > 0,
        part_index: i,
        explode_dir: [0, 0, i === 0 ? -1 : 1] as [number, number, number],
        triangle_count: 1000,
        positions: makeDemoBox(0, 0, zs[i], Math.max(zs[i] + 1, zs[i + 1]), 36, 26),
        bbox_min: [-36, -26, zs[i]] as [number, number, number],
        bbox_max: [36, 26, Math.max(zs[i] + 1, zs[i + 1])] as [number, number, number],
      })),
    };
  }
  const packet = await invoke<ArrayBuffer>("split_multi_cmd", { cuts, arrangePlate, requestId, modelId, plateOptions })
    .catch(err => { throw SplitError.from(err, lang); });
  return currentSplit(previewPacket<MultiSplitResponseDto>(packet));
}

export async function splitDestinations(resultId:number, outPath:string|null, plateIndex:number): Promise<Destinations> {
  if (resultId !== revision) throw staleResult();
  if (!isTauriRuntime()) return {paths:[],existing:[]};
  return invoke<Destinations>('split_destinations_cmd', {resultId,outPath,plateIndex});
}

export async function exportSplit(
  outPath: string | null,
  launchSolidcraft: boolean,
  smooth: boolean,
  resultId: number,
  plateIndex = 0,
  confirmedPaths: string[] = [],
): Promise<ActionOutcomeDto> {
  if (!resultId || resultId !== revision) throw staleResult();
  if (!isTauriRuntime()) {
    return {
      ok: true,
      message: launchSolidcraft
        ? "Demo mode: exported and launched SolidCraft."
        : "Demo mode: exported Goku+bust_split.3mf.",
      paths: [],
    };
  }
  return invoke<ActionOutcomeDto>("export_split_cmd", { outPath, launchSolidcraft, smooth, resultId, plateIndex, overwrite:confirmedPaths.length > 0, confirmedPaths });
}

// Demo mode (no desktop runtime) mirrors the native cost model closely enough for the UI to be exercised.
const demoOverrides = new Map<number, CostOverrides>();
let demoBusiness = DEFAULT_BUSINESS_SETTINGS;

function demoCost(req: PresetRequest, power: PowerSettings, priceOverride: number | null): CostBreakdown {
  const watts = power.printer_watts;
  const rate =
    typeof power.tariff === "object"
      ? power.tariff.Custom
      : ({ Tier1: 1901, Tier2: 2289, Tier3: 2894, Tier4: 3456, Tier5: 3844, Commercial: 3117 }[power.tariff] ?? 2894);
  const batch = Math.max(1, req.batch_qty);
  const autoSupport = req.support_mode === "Off" ? 0 : 12 * batch;
  const autoModel = 148.7 * batch;
  const autoHours = (autoSupport ? 7.59 : 7) * batch;
  const o = demoOverrides.get(batch) ?? DEFAULT_COST_OVERRIDES;
  const model = o.model_g ?? autoModel;
  const support = o.support_g ?? autoSupport;
  const hours = o.hours ?? autoHours;
  const grams = o.total_g ?? (model + support);
  const price = o.price_per_kg ?? priceOverride ?? req.price_per_kg_vnd
    ?? MOCK_ENV.catalog.find(item => item.material === req.material)?.current_vnd_per_kg ?? 165000;
  const b = demoBusiness;
  const filVnd = (grams / 1000) * price;
  const kwh = (watts / 1000) * hours;
  const powerVnd = kwh * rate * (1 + power.vat_pct / 100);
  const machine = hours * b.machine_vnd_per_hour;
  const failure = (filVnd + powerVnd + machine) * b.failure_pct / (100 - b.failure_pct);
  const labor = (b.labor_minutes / 60) * b.labor_vnd_per_hour;
  const packaging = b.packaging_vnd * batch;
  const total = filVnd + powerVnd + machine + failure + labor + packaging;
  const perUnit = total / batch;
  const priceFor = (m: number) =>
    Math.ceil(perUnit / (1000 - 10 * m - 10 * b.platform_fee_pct)) * 1000;
  const low = Math.min(b.margin_pct, Math.max(10, b.margin_pct - 15));
  const high = Math.max(b.margin_pct, Math.min(80, 99 - b.platform_fee_pct, b.margin_pct + 15));
  const suggested = priceFor(b.margin_pct);
  const net = (p: number) => p * (1 - b.platform_fee_pct / 100);
  const market = b.market_price_vnd;
  const achieved = (p: number) => p > 0 ? (net(p) - perUnit) / p * 100 : 0;
  const overridden = o.total_g != null || o.model_g != null || o.support_g != null || o.hours != null;
  return {
    filament_g: grams, model_g: model, support_g: support, filament_vnd: filVnd, kwh, power_vnd: powerVnd,
    machine_vnd: machine, labor_vnd: labor, failure_vnd: failure, packaging_vnd: packaging,
    total_vnd: total, per_unit_vnd: perUnit, print_hours: hours, vat_pct: power.vat_pct, watts,
    rate_vnd_per_kwh: rate, source: overridden ? "Override" : "Estimate",
    source_detail: overridden ? "manual override" : "heuristic estimate",
    batch_qty: batch, price_per_kg_vnd: price,
    auto_model_g: autoModel, auto_support_g: autoSupport, auto_hours: autoHours,
    pricing: {
      cost_per_unit_vnd: perUnit, price_low_vnd: priceFor(low), price_suggested_vnd: suggested,
      price_high_vnd: priceFor(high), margin_low_pct: achieved(priceFor(low)), margin_pct: achieved(suggested), margin_high_pct: achieved(priceFor(high)),
      platform_fee_pct: b.platform_fee_pct, profit_per_unit_vnd: net(suggested) - perUnit,
      market_price_vnd: market, market_margin_pct: market ? ((net(market) - perUnit) / market) * 100 : null,
      market_profit_vnd: market ? net(market) - perUnit : null,
      suggested_above_market: market != null && suggested > market,
      market_below_cost: market != null && net(market) < perUnit,
    },
  };
}

export async function computeCost(
  req: PresetRequest,
  power: PowerSettings,
  priceOverride: number | null,
  resultId?: number | null,
  plateIndex = 0,
): Promise<CostBreakdown> {
  const target = presetTarget(resultId, plateIndex);
  if (!isTauriRuntime()) return demoCost(req, power, priceOverride);
  const response = await invoke<CostBreakdown>("compute_cost_cmd", { req, power, priceOverride, target });
  if (target && (target.analysis_id !== analysisId || target.result_id !== revision)) throw staleResult();
  return response;
}

/** Stores manual weights/hours and the shop-cost policy natively, then re-prices the open model. */
export async function setCostInputs(
  req: PresetRequest,
  power: PowerSettings,
  overrides: CostOverrides,
  business: BusinessSettings,
  resultId?: number | null,
  plateIndex = 0,
): Promise<CostBreakdown> {
  const target = presetTarget(resultId, plateIndex);
  if (!isTauriRuntime()) {
    if (business.margin_pct + business.platform_fee_pct >= 100) throw new Error('Margin + fee must be below 100%.');
    demoOverrides.set(req.batch_qty, overrides);
    demoBusiness = business;
    return demoCost(req, power, null);
  }
  const source = modelId;
  const result = await invoke<CostBreakdown>("set_cost_inputs_cmd", { modelId, target, req, power, overrides, business });
  if (source !== modelId || (target && (target.analysis_id !== analysisId || target.result_id !== revision))) throw staleResult();
  return result;
}

/** Feeds a finished print's real grams/hours into the estimator's calibration. */
export async function recordActual(
  req: PresetRequest,
  power: PowerSettings,
  actualG: number,
  actualHours: number,
): Promise<CostBreakdown> {
  if (!isTauriRuntime()) return demoCost(req, power, null);
  return invoke<CostBreakdown>("record_actual_cmd", { modelId, req, power, actualG, actualHours });
}

export async function runSlicer(
  req: PresetRequest,
  power: PowerSettings,
): Promise<[SlicerMetrics, CostBreakdown]> {
  const source = modelId;
  const response = await invoke<[SlicerMetrics, CostBreakdown]>("run_slicer_cmd", { req, power, modelId });
  if (source !== modelId) throw staleResult();
  return response;
}

export async function savePrices(prices: Record<string, number>): Promise<ActionOutcomeDto> {
  if (!isTauriRuntime()) {
    return { ok: true, message: "Demo mode: saved prices.", paths: [] };
  }
  return invoke<ActionOutcomeDto>("save_prices_cmd", { prices });
}

export async function revealPath(path: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("reveal_path_cmd", { path });
}

function requireNativeUpdate() {
  if (!isTauriRuntime()) throw new Error('In-app updates require the Windows release.');
}

export async function openUpdatePage() {
  requireNativeUpdate();
  return invoke<void>('open_update_page');
}

export const updateHost = {
  async check() {
    requireNativeUpdate();
    return invoke<UpdateInfoDto>('check_for_updates');
  },
  async result() {
    if (!isTauriRuntime()) return null;
    return invoke<UpdateResult | null>('get_update_result');
  },
  async stage(expectedVersion: string, progress: (event: UpdateProgress) => void) {
    requireNativeUpdate();
    const onProgress = new Channel<UpdateProgress>(progress);
    return invoke<ActionOutcomeDto>('apply_update', { expectedVersion, onProgress });
  },
  async restart(expectedVersion: string) {
    requireNativeUpdate();
    return invoke<ActionOutcomeDto>('restart_update', { expectedVersion });
  },
};

// --- Browser preview mock helpers (only used when running Vite outside Tauri) ---
function makeDemoBox(
  cx: number,
  cy: number,
  z0: number,
  z1: number,
  rx: number,
  ry: number,
): number[] {
  const x0 = cx - rx,
    x1 = cx + rx,
    y0 = cy - ry,
    y1 = cy + ry;
  const v = [
    [x0, y0, z0],
    [x1, y0, z0],
    [x1, y1, z0],
    [x0, y1, z0],
    [x0, y0, z1],
    [x1, y0, z1],
    [x1, y1, z1],
    [x0, y1, z1],
  ];
  const tris = [
    [0, 2, 1],
    [0, 3, 2],
    [4, 5, 6],
    [4, 6, 7],
    [0, 1, 5],
    [0, 5, 4],
    [2, 3, 7],
    [2, 7, 6],
    [1, 2, 6],
    [1, 6, 5],
    [3, 0, 4],
    [3, 4, 7],
  ];
  const out: number[] = [];
  for (const [a, b, c] of tris) {
    out.push(...v[a], ...v[b], ...v[c]);
  }
  return out;
}

const MOCK_ENV: EnvironmentDto = {
  creality: {
    installed: true,
    version_label: "7.3",
    ver_dir: "C:\\Users\\Admin\\AppData\\Roaming\\Creality\\Creality Print\\7.3",
    system_process_dir: null,
    system_filament_dir: null,
    user_dirs: ["C:\\Users\\Admin\\AppData\\Roaming\\Creality\\Creality Print\\7.3\\user\\default"],
    preset_version: "26.11.25.20",
  },
  slicer_name: null,
  slicer_path: null,
  solidcraft_path: "C:\\Program Files\\SolidCraft\\solidcraft.exe",
  evn_effective: "2026-11-01 (Decision 2892/QD-BCT)",
  business: DEFAULT_BUSINESS_SETTINGS,
  catalog: [
    { id: "Petg", material: "Petg", name: "PETG basic", min_vnd_per_kg: 110000, default_vnd_per_kg: 120000, max_vnd_per_kg: 130000, current_vnd_per_kg: 120000 },
    { id: "PetgSilk", material: "PetgSilk", name: "PETG silk", min_vnd_per_kg: 110000, default_vnd_per_kg: 120000, max_vnd_per_kg: 130000, current_vnd_per_kg: 120000 },
    { id: "PetgMatte", material: "PetgMatte", name: "PETG matte", min_vnd_per_kg: 110000, default_vnd_per_kg: 120000, max_vnd_per_kg: 130000, current_vnd_per_kg: 120000 },
    { id: "Pla", material: "Pla", name: "PLA (budget)", min_vnd_per_kg: 140000, default_vnd_per_kg: 145000, max_vnd_per_kg: 150000, current_vnd_per_kg: 145000 },
    { id: "PlaPlus", material: "PlaPlus", name: "PLA+", min_vnd_per_kg: 160000, default_vnd_per_kg: 165000, max_vnd_per_kg: 170000, current_vnd_per_kg: 165000 },
    { id: "EnderPla", material: "EnderPla", name: "Ender-PLA", min_vnd_per_kg: 150000, default_vnd_per_kg: 165000, max_vnd_per_kg: 190000, current_vnd_per_kg: 165000 },
    { id: "PlaMatte", material: "PlaMatte", name: "PLA Matte", min_vnd_per_kg: 170000, default_vnd_per_kg: 195000, max_vnd_per_kg: 230000, current_vnd_per_kg: 195000 },
    { id: "PlaSilk", material: "PlaSilk", name: "PLA Silk", min_vnd_per_kg: 200000, default_vnd_per_kg: 235000, max_vnd_per_kg: 290000, current_vnd_per_kg: 235000 },
    { id: "HyperPla", material: "HyperPla", name: "Hyper PLA", min_vnd_per_kg: 230000, default_vnd_per_kg: 280000, max_vnd_per_kg: 340000, current_vnd_per_kg: 280000 },
    { id: "Tpu", material: "Tpu", name: "TPU 95A", min_vnd_per_kg: 320000, default_vnd_per_kg: 380000, max_vnd_per_kg: 550000, current_vnd_per_kg: 380000 },
    { id: "Abs", material: "Abs", name: "ABS", min_vnd_per_kg: 180000, default_vnd_per_kg: 210000, max_vnd_per_kg: 290000, current_vnd_per_kg: 210000 },
    { id: "Asa", material: "Asa", name: "ASA", min_vnd_per_kg: 250000, default_vnd_per_kg: 310000, max_vnd_per_kg: 420000, current_vnd_per_kg: 310000 },
    { id: "PetgCf", material: "PetgCf", name: "PETG-CF", min_vnd_per_kg: 300000, default_vnd_per_kg: 390000, max_vnd_per_kg: 450000, current_vnd_per_kg: 390000 },
  ],
  samples: [
    { name: "Goku+bust.3mf", path: "demo://Goku+bust.3mf", ext: "3mf", size_mb: 14.2 },
    { name: "Comb_Gia_Han.3mf", path: "demo://Comb_Gia_Han.3mf", ext: "3mf", size_mb: 2.1 },
  ],
  app_version: "0.10.0",
};

function buildMockLoadResponse(path: string, req: PresetRequest, power: PowerSettings): LoadModelResponse {
  const fileName = path.split(/[\\/]/).pop() || "Goku+bust.3mf";
  const positions = [
    ...makeDemoBox(0, 0, 0, 32, 34, 28),
    ...makeDemoBox(0, 0, 32, 108, 42, 30),
    ...makeDemoBox(0, 0, 108, 159, 32, 26),
  ];
  return {
    file_path: path,
    file_name: fileName,
    color_count: path.toLowerCase().includes("dog") ? 2 : 1,
    is_3mf: path.toLowerCase().endsWith(".3mf"),
    mesh_summary: {
      part_count: 1,
      total_triangles: 148200,
      bbox_mm: [101.2, 82.4, 159.1],
      bbox_min: [-50.6, -41.2, 0],
      bbox_max: [50.6, 41.2, 159.1],
      volume_cm3: 254.3,
      all_watertight: true,
    },
    analysis: {
      bbox_mm: { size_x: 101.2, size_y: 82.4, size_z: 159.1 },
      volume_cm3: 254.3,
      total_triangles: 148200,
      overhangs: { area_over_45_mm2: 5120, area_over_55_mm2: 3097, area_over_65_mm2: 1640, needs_support: true },
      colors: { distinct_colors: 1, estimated_swaps: 0, color_mode: "Single" },
      classification: {
        archetype: "figurine-trophy",
        confidence: 0.91,
        reasons: [
          "Tall 3D sculptural profile (Z=159.1mm, height/contact=3.92)",
          "Curved/sculpted upper surfaces detected",
          "Organic/sculpted overhangs (1640mm² ≥ 65°, 1457mm² 55–65°)",
        ],
      },
      fits_build_volume: true,
    },
    bundle: {
      preset: {},
      preset_json_pretty: "{}",
      effective: {
        preset_name: "0.12mm Goku Bust @SPARKX i7 0.4 nozzle",
        inherits: "0.12mm Fine @Creality SPARKX i7 0.4 nozzle",
        archetype: "figurine-trophy",
        material: "EnderPla",
        layer_height_mm: "0.12",
        part_height_mm: 159.1,
        orientation_mode: "Face-Up",
        support_mode: "tree-slim",
        support_on_build_plate_only: true,
        support_critical_regions_only: true,
        brim_type: "outer_only",
        brim_width_mm: 5,
        iron_flat_top: false,
        enable_scarf: true,
        wall_loops: 3,
        wall_sequence: "inner/outer",
        infill_pattern: "gyroid",
        infill_density_pct: 15,
        color_mode: "Single",
        estimated_swaps: 0,
      },
      validation: { valid: true, errors: [], warnings: [] },
      warnings: [],
    },
    bundle_error: null,
    slicer_metrics: null,
    cost: demoCost(req, power, null),
    preview_parts: [
      {
        name: "Goku_Bust",
        is_part_b: false,
        part_index: 0,
        explode_dir: [0, 0, 1],
        triangle_count: 148200,
        positions,
        bbox_min: [-42, -30, 0],
        bbox_max: [42, 30, 159],
      },
    ],
  };
}

function buildMockSplitResponse(params: SplitRequestDto): SplitResponseDto {
  const z = params.mode === "manual_z" ? params.z_mm : 80;
  return {
    result_id: revision,
    part_count: 2,
    report: {
      plane_origin: [0, 0, z],
      plane_normal: [0, 0, 1],
      cap_area_mm2: 2480,
      joints: [
        { id: 0, center: [-14, 0, z], radius_mm: 6, depth_mm: 9, wall_mm: 5.28, kind: params.joint },
        { id: 1, center: [14, 0, z], radius_mm: 6, depth_mm: 9, wall_mm: 5.42, kind: params.joint },
      ],
      min_wall_ok: true,
      warnings: [],
      watertight_a: true,
      watertight_b: true,
      orig_volume_mm3: 254300,
      vol_a_mm3: 128100,
      vol_b_mm3: 126198,
      volume_error_pct: 0.001,
      min_measured_wall_mm: 5.28,
      cap_gap_mm: 0.001,
      measured_radial_clear_mm: params.joint === "square_auto" ? 0.15 : params.radial_clear,
      measured_axial_clear_mm: params.axial_clear,
      interlock_depth_mm: 9.0,
    },
    preview_parts: [
      {
        name: "Goku_Bust_A",
        is_part_b: false,
        part_index: 0,
        explode_dir: [0, 0, -1],
        triangle_count: 74100,
        positions: makeDemoBox(0, 0, 0, z, 38, 28),
        bbox_min: [-38, -28, 0],
        bbox_max: [38, 28, z],
      },
      {
        name: "Goku_Bust_B",
        is_part_b: true,
        part_index: 1,
        explode_dir: [0, 0, 1],
        triangle_count: 74100,
        positions: makeDemoBox(0, 0, z, 159, 36, 26),
        bbox_min: [-36, -26, z],
        bbox_max: [36, 26, 159],
      },
    ],
  };
}
