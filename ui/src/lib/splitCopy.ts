import type { Lang } from './types';

// Engine labels are stable identifiers. Preserve custom labels verbatim.
const seams = new Map([
  ['Neck', ['Gốc cổ', 'Neck base', 'Head']],
  ['Right shoulder', ['Vai phải', 'Right shoulder', 'Right arm']],
  ['Left shoulder', ['Vai trái', 'Left shoulder', 'Left arm']],
  ['Right hip', ['Hông phải', 'Right hip', 'Right leg']],
  ['Left hip', ['Hông trái', 'Left hip', 'Left leg']],
  ['Manual seam', ['Đường tự vẽ', 'Manual seam']],
]);
const parts = new Map([
  ['Torso', 'Thân'], ['Upper torso', 'Thân trên'], ['Lower torso', 'Thân dưới'],
  ['Head', 'Đầu và cổ'], ['Right arm', 'Tay phải'], ['Left arm', 'Tay trái'],
  ['Right leg', 'Chân phải'], ['Left leg', 'Chân trái'], ['Manual seam', 'Đường tự vẽ'],
]);

export function seamName(label: string, lang: Lang) {
  return seams.get(label)?.[lang === 'vi' ? 0 : 1] ?? label;
}
export function partName(label: string, lang: Lang) {
  if (lang === 'vi') return parts.get(label) ?? label;
  return label === 'Head' ? 'Head and neck' : label;
}
export function seamPart(label: string, lang: Lang) {
  const name = seams.get(label)?.[2];
  return name ? partName(name, lang) : '';
}
export function splitNumber(value: number, lang: Lang, digits = 2) {
  const text = value.toFixed(digits);
  return lang === 'vi' ? text.replace('.', ',') : text;
}

export function splitCopy(lang: Lang) {
  const vi = lang === 'vi';
  return {
    title: vi ? 'Đường cắt' : 'Cut lines',
    collapse: vi ? 'Thu gọn bảng' : 'Collapse inspector',
    suggest: vi ? 'Gợi ý tự động' : 'Auto suggest',
    draw: vi ? 'Vẽ đường' : 'Draw seam',
    empty: vi ? 'Tìm đường cắt theo bề mặt hoặc tự vẽ trên mô hình.' : 'Find seams automatically or draw one on the model.',
    drawing: vi ? 'Kéo một hoặc nhiều nét quanh khớp: được xoay mô hình, nhấc chuột hoặc vẽ ngược chiều giữa các nét. Chọn Thêm đường cắt để tự căn chỉnh và khép vòng. Muốn vẽ chính xác, đặt ít nhất 4 điểm rồi bấm lại điểm đầu.' : 'Drag one or more strokes around the joint. Rotate the model, lift the mouse or draw in either direction between strokes. Choose Add cut to align and close the loop automatically. For precise placement, click at least 4 points and click the first again.',
    mixed: vi ? 'Để cắt cùng đường bề mặt, chạm vào mô hình để tạo mặt phẳng cục bộ có bán kính. Tắt mặt phẳng toàn phần, mảng vẽ hoặc khớp đuôi én.' : 'Tap the model to add a local plane with a radius alongside surface seams. Disable full planes, painted cuts or dovetails.',
    count: (n: number, surface: boolean) => vi ? `${n} đường ${surface ? 'theo bề mặt' : 'cắt'}` : `${n} ${surface ? 'surface seam' : 'cut'}${n === 1 ? '' : 's'}`,
    hide: vi ? 'Ẩn' : 'Hide', show: vi ? 'Hiện' : 'Show',
    showAll: vi ? 'Hiện tất cả' : 'Show all',
    include: vi ? 'Dùng đường này' : 'Include this cut',
    off: vi ? 'Đã tắt' : 'Off',
    point: vi ? 'Điểm' : 'Point',
    pointHint: vi ? 'Kéo một điểm trên mô hình để chỉnh đường cắt.' : 'Drag a point on the model to adjust the seam.',
    reset: vi ? 'Đặt lại đường cắt' : 'Reset seam',
    removePoint: vi ? 'Xóa điểm' : 'Remove point',
    movePoint: vi ? 'Dịch điểm' : 'Move point',
    moveHint: vi ? 'Dịch theo trục lắp, tối đa 5 mm mỗi lần.' : 'Move along the insertion axis by up to 5 mm at a time.',
    isolate: vi ? 'Chỉ xem' : 'Isolate',
    isolateCut: vi ? 'Chỉ xem phần này' : 'Isolate this part',
    exitSolo: vi ? 'Thoát chế độ xem riêng' : 'Exit isolation',
    joint: vi ? 'Khớp nối' : 'Connector',
    style: vi ? 'Kiểu chốt' : 'Peg type',
    autoFit: vi ? 'Tự động' : 'Auto',
    manualFit: vi ? 'Chỉnh tay' : 'Manual',
    fitRange: vi ? 'Tự tính theo chiều rộng chốt: 0,12–0,15 mm mỗi bên.' : 'Based on peg width: 0.12–0.15 mm per side.',
    width: vi ? 'Rộng' : 'Width',
    radial: vi ? 'Độ hở mỗi bên' : 'Clearance per side',
    axial: vi ? 'Độ hở đáy lỗ' : 'Socket end clearance',
    shared: vi ? 'Độ hở đáy dùng chung. Độ hở mỗi bên chỉ áp dụng cho các khớp chỉnh tay.' : 'All joints share the end gap. Side clearance applies only to manual fits.',
    legacy: vi ? 'Mặt phẳng và vùng vẽ' : 'Planes and painted cuts',
    planar: vi ? 'Gợi ý mặt phẳng' : 'Suggest planes',
    arrange: vi ? 'Xếp bàn ưu tiên chất lượng' : 'Arrange for print quality',
    bed: vi ? 'Bàn in' : 'Print bed',
    plate: (n:number, count:number) => `${vi ? 'Bàn' : 'Plate'} ${n} / ${count}`,
    prevPlate: vi ? 'Bàn trước' : 'Previous plate',
    nextPlate: vi ? 'Bàn sau' : 'Next plate',
    optimize: vi ? 'Tối ưu lại' : 'Optimize again',
    singleMaterial: vi ? 'Một vật liệu. Nếu cần tháp xả, hãy xếp lại trong phần mềm cắt lớp.'
      : 'Single material. If you need a purge tower, rearrange in the slicer.',
    quality: vi ? 'Ưu tiên chất lượng' : 'Quality first',
    clearance: vi ? 'Brim vượt lề bàn. Tối ưu lại trước khi xuất hoặc cài preset.' : 'Brim exceeds plate clearance. Optimize again before exporting or installing.',
    resetProfiles: vi ? 'Đường cắt đã thay đổi. Hãy kiểm tra lại preset từng bàn.' : 'Cuts changed. Review each plate’s preset again.',
    legacyLayout: vi ? 'Xếp theo kích thước, chưa tối ưu hướng khớp.' : 'Arranged by size, not optimized for joint orientation.',
    unarranged: vi ? 'Xuất ở tư thế lắp ráp, không xếp bàn.' : 'Exports in assembly position, without bed placement.',
    reasons: vi ? {neck:'Cổ xuống, tóc lên',stable:'Đế vững',flat:'Mặt phẳng áp bàn',joint:'Bảo vệ khớp',support:'Giảm support'}
      : {neck:'Neck down, crown up',stable:'Stable base',flat:'Flat face on bed',joint:'Protects joint',support:'Less support'},
    neckSupport: vi ? 'Cần support quanh cổ. Kiểm tra dưới cằm và tránh để support chạm mặt.' : 'Support the neck. Check under the chin and keep supports off the face.',
    checkSupport: vi ? 'Kiểm tra độ bám và support trong phần mềm cắt lớp.' : 'Check adhesion and supports in the slicer.',
    overhang: vi ? 'Vùng nhô' : 'Overhang',
    contact: vi ? 'Bám bàn' : 'Contact',
    install: vi ? 'Cài preset' : 'Install preset',
    editPreset: vi ? 'Xem và chỉnh preset' : 'Review preset',
    saveJson: vi ? 'Lưu JSON' : 'Save JSON',
    currentOnly: (n:number) => vi ? `Preset, STL và SolidCraft: chỉ bàn ${n}.` : `Preset, STL and SolidCraft: plate ${n} only.`,
    files: (n:number) => vi ? `Xuất ${n} tệp 3MF` : `Export ${n} 3MF files`,
    estimate: vi ? 'Ước tính bàn này' : 'Plate estimate',
    invalidPreset: vi ? 'Preset chưa hợp lệ. Mở để kiểm tra.' : 'Invalid preset. Review its settings.',
    preview: vi ? 'Xem trước' : 'Preview',
    previewN: (n: number) => vi ? `Xem trước ${n} phần` : `Preview ${n} parts`,
    assembled: vi ? 'Ghép lại' : 'Assembled',
    apart: vi ? 'Tách rời' : 'Exploded',
    distance: vi ? 'Khoảng tách' : 'Separation',
    parts: (n: number) => vi ? `${n} phần` : `${n} part${n === 1 ? '' : 's'}`,
    pair: vi ? 'Xem chốt và lỗ' : 'Inspect peg and socket',
    choosePair: vi ? 'Chọn khớp' : 'Select connector',
    peg: vi ? 'Chốt' : 'Peg', socket: vi ? 'Lỗ' : 'Socket',
    markers: vi ? 'Hiện vị trí khớp' : 'Show joint markers',
    back: vi ? 'Sửa đường cắt' : 'Edit cuts',
    analyze: vi ? 'Phân tích các phần' : 'Analyze parts',
    analyzing: vi ? 'Đang phân tích…' : 'Analyzing…',
    analyzeHint: vi ? 'Tính lại preset và chi phí theo bố trí khi xuất.' : 'Recalculate print settings and cost using the export layout.',
    measured: vi ? 'Số đo khớp' : 'Joint measurements',
    order: vi ? 'Thứ tự lắp' : 'Assembly order',
    pegLength: vi ? 'chốt dài' : 'peg length',
    socketDepth: vi ? 'lỗ sâu' : 'socket depth',
    openMesh: vi ? 'Có phần chưa kín khối.' : 'Some parts are not watertight.',
    blocked: vi ? 'Chưa thể xuất. Kiểm tra lại đường cắt và khớp nối.' : 'Export unavailable. Check the cuts and connectors.',
    fitNote: vi ? 'Số đo trên mô hình, chưa thử lắp bản in.' : 'Model measurements only. Printed fit has not been tested.',
  };
}
