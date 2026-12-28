import { Matrix4, Quaternion, Vector3 } from 'three';
import type { EffectiveSummary, Lang, LayerHeightChoice, Placement, PlateOptions, PowerSettings, PresetRequest, PrintPlate } from './types';

export const PLATE_MM = 260;
// CAD bed coordinates start at the front left. Scene origin is the bed centre, Y up.
const bed = new Matrix4().makeRotationX(-Math.PI / 2).setPosition(-PLATE_MM / 2, 0, PLATE_MM / 2);
export function plateMatrix(p:Placement) {
  return new Matrix4().makeRotationFromQuaternion(new Quaternion(...p.quat))
    .setPosition(new Vector3(...p.translation)).premultiply(bed);
}

type ReviewVisibility = {isolatedPart:number|null; hiddenPartIds:number[]; selectedPartId:number|null};
const showEntirePlate:ReviewVisibility = {isolatedPart:null,hiddenPartIds:[],selectedPartId:null};
export function reviewVisibility(reviewing:boolean, plate:PrintPlate|undefined, selection:ReviewVisibility) {
  // Preset views always show every member, regardless of what was isolated in assembly review.
  if (!reviewing || (plate && selection.isolatedPart !== null &&
    !plate.placements.some(p => p.part_index === selection.isolatedPart))) return showEntirePlate;
  return selection;
}

export function layerAllowed(nozzle:string, choice:LayerHeightChoice, effective?:string) {
  const max = Number(nozzle) * 0.8;
  const fits = (mm:number) => mm > 0 && mm <= max;
  // Lh016 is 16 hundredths of a millimetre. Auto must also fit once analyzed.
  return (choice === 'Auto' || fits(Number(choice.slice(2)) / 100)) &&
    (effective === undefined || fits(Number(effective)));
}
export const stockLayer:Record<string,string> = {'0.2':'0.10','0.6':'0.30','0.8':'0.40'};
export function nozzlePatch(nozzle:string, layer_height:LayerHeightChoice):Partial<PresetRequest> {
  return {nozzle,layer_height:!stockLayer[nozzle] && layerAllowed(nozzle,layer_height) ? layer_height : 'Auto'};
}

/** Plate packing reserves brim/support clearance, not a second-material purge tower. */
export function initialPlateRequest(req:PresetRequest):PresetRequest {
  const incompatible = new Set(['enable_prime_tower','support_interface_filament','support_filament','layer_height']);
  return {
    ...req,...nozzlePatch(req.nozzle,req.layer_height),color_mode_override:'single',estimated_swaps_override:0,
    support_interface_material:'Same',support_interface_filament_slot:null,
    custom_overrides:Object.fromEntries(Object.entries(req.custom_overrides).filter(([k]) => !incompatible.has(k.trim()))),
  };
}

export type PlateProfile = { req:PresetRequest; power:PowerSettings; margin:number };
export function requiredMargin(req:PresetRequest, effective?:Pick<EffectiveSummary,'brim_type'|'brim_width_mm'>,
  preset?:Record<string,unknown>) {
  const setting = (value:unknown) => Array.isArray(value) ? value[0] : value;
  const type = setting(preset?.brim_type) ?? effective?.brim_type ?? req.custom_overrides.brim_type ?? req.brim_override;
  const width = setting(preset?.brim_width) ?? effective?.brim_width_mm ?? req.custom_overrides.brim_width ?? req.brim_width_mm;
  const brim = type === 'no_brim' || type === 'NoBrim' ? 0 : Number(width);
  return Math.max(10, (Number.isFinite(brim) ? brim : 0) + 2);
}

// Indexed by source part, never the order of placements in a packed plate. Shared settings
// are immutable; editing one plate replaces the references of just its members.
export function plateOptions(members:PlateProfile[]):PlateOptions {
  const groups = new Map<string,number>();
  return { margins:members.map(m => m.margin), groups:members.map(({req,power}) => {
    const key = JSON.stringify([req,power]);
    if (!groups.has(key)) groups.set(key,groups.size);
    return groups.get(key)!;
  }) };
}
export function plateMembers(plates:PrintPlate[], members:PlateProfile[]) {
  const {groups} = plateOptions(members);
  const seen = new Set<number>();
  const invalid = new Error('Invalid plate membership');
  const profiles = plates.map(({placements}) => {
    if (!placements.length) throw invalid;
    const first = placements[0].part_index;
    for (const {part_index:id} of placements) {
      if (!members[id] || seen.has(id) || groups[first] !== groups[id]) throw invalid;
      seen.add(id);
    }
    return members[first];
  });
  if (seen.size !== members.length) throw invalid;
  return profiles;
}

export function rememberPlate(members:PlateProfile[], plate:PrintPlate, profile:PlateProfile) {
  const next = members.slice();
  for (const {part_index} of plate.placements) next[part_index] = profile;
  return next;
}
export function needsRepack(plates:PrintPlate[], members:PlateProfile[]) {
  return plates.some(p => p.placements.some(({part_index}) => members[part_index].margin > p.margin_mm + 0.001));
}

// A failed repack invalidates the old native snapshot. Let the operator recover
// without discarding material, nozzle, costs or unrelated per-group edits.
export function resetWideBrims(members:PlateProfile[]):PlateProfile[] {
  return members.map(profile => {
    if (profile.margin <= 10) return profile;
    const custom_overrides = {...profile.req.custom_overrides};
    delete custom_overrides.brim_type;
    delete custom_overrides.brim_width;
    return {...profile,margin:10,req:{...profile.req,custom_overrides,brim_override:'Auto',brim_width_mm:null}};
  });
}

export type Destinations = {paths:string[];existing:string[]};
type Ask = (text:string) => Promise<boolean>;
/** Null cancels. A positive answer only authorizes overwrites if collisions were listed. */
export async function promptDestinations({paths,existing}:Destinations, lang:Lang, ask:Ask) {
  if (paths.length < 2 && !existing.length) return false;
  const vi = lang === 'vi';
  const message = [vi ? 'Lưu các tệp sau?' : 'Save these files?', ...paths];
  if (existing.length) message.push('',vi ? 'Ghi đè các tệp đã có?' : 'Replace these existing files?', ...existing);
  return await ask(message.join('\n')) ? existing.length > 0 : null;
}
// Writing a process to disk does not select it or prove that Creality loaded it.
export function presetReceipt(name:string, lang:Lang) {
  return lang === 'vi'
    ? `Đã ghi preset “${name}”. Mở lại Creality Print, đăng nhập rồi vào Prepare → Process để chọn preset này.`
    : `Saved “${name}”. Reopen Creality Print, sign in and select it under Prepare → Process.`;
}

export async function writePreset<T>(write:(overwrite:boolean, confirmedPaths?:string[])=>Promise<T>,
  current:()=>boolean, ask:Ask, kind:'install'|'json'='json') {
  if (!current()) return null;
  try { return await write(false); }
  catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    if (!message.startsWith('PRESET_EXISTS:')) throw err;
    if (!current()) return null;
    const detail = message.slice('PRESET_EXISTS:'.length).trim();
    let paths:string[]|undefined;
    if (kind === 'install') {
      // Only the native list is authoritative. Never parse paths from formatted error text.
      const decoded:unknown = JSON.parse(detail);
      if (!Array.isArray(decoded) || !decoded.length || decoded.some(path =>
        typeof path !== 'string' || !path.trim() || /[\r\n\0]/.test(path))) throw err;
      paths = decoded;
    }
    if (!await ask(paths ? paths.join('\n') : detail) || !current()) return null;
    return write(true,paths);
  }
}
