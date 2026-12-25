export const CROP_FRAME_SIZE = 280;
export const AVATAR_OUTPUT_SIZE = 512;
export const MIN_AVATAR_ZOOM = 1;
export const MAX_AVATAR_ZOOM = 3;

export interface CropState {
  naturalWidth: number;
  naturalHeight: number;
  zoom: number;
  offsetX: number;
  offsetY: number;
}

export interface CoverSize {
  width: number;
  height: number;
}

const MIME_EXTENSIONS: Record<string, string> = {
  'image/webp': 'webp',
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
};

export function extensionForMime(mime: string): string {
  const normalized = mime.split(';')[0]?.trim().toLowerCase() ?? '';
  return MIME_EXTENSIONS[normalized] ?? 'png';
}

export function buildAvatarFilename(
  userId: number,
  mime: string,
  timestamp: number = Date.now(),
): string {
  const safeId = Number.isSafeInteger(userId) && userId > 0 ? userId : 0;
  const safeTime = Number.isFinite(timestamp) ? Math.floor(timestamp) : Date.now();
  return `avatar-${safeId}-${safeTime}.${extensionForMime(mime)}`;
}

export function computeCoverSize(
  naturalWidth: number,
  naturalHeight: number,
  frameSize: number = CROP_FRAME_SIZE,
): CoverSize {
  if (naturalWidth <= 0 || naturalHeight <= 0) {
    return { width: frameSize, height: frameSize };
  }
  const scale = Math.max(frameSize / naturalWidth, frameSize / naturalHeight);
  return {
    width: naturalWidth * scale,
    height: naturalHeight * scale,
  };
}

export function clampCropOffset(
  offsetX: number,
  offsetY: number,
  baseWidth: number,
  baseHeight: number,
  zoom: number,
  frameSize: number = CROP_FRAME_SIZE,
): { offsetX: number; offsetY: number } {
  const maxX = Math.max(0, (baseWidth * zoom - frameSize) / 2);
  const maxY = Math.max(0, (baseHeight * zoom - frameSize) / 2);
  return {
    offsetX: Math.min(maxX, Math.max(-maxX, offsetX)) || 0,
    offsetY: Math.min(maxY, Math.max(-maxY, offsetY)) || 0,
  };
}

export function computeSourceRect(
  state: CropState,
  frameSize: number = CROP_FRAME_SIZE,
): { sx: number; sy: number; sw: number; sh: number } {
  const base = computeCoverSize(state.naturalWidth, state.naturalHeight, frameSize);
  const displayW = base.width * state.zoom;
  const displayH = base.height * state.zoom;
  const clamped = clampCropOffset(
    state.offsetX,
    state.offsetY,
    base.width,
    base.height,
    state.zoom,
    frameSize,
  );
  const scaleToNatural = state.naturalWidth / displayW;
  const sx = ((displayW - frameSize) / 2 - clamped.offsetX) * scaleToNatural;
  const sy = ((displayH - frameSize) / 2 - clamped.offsetY) * scaleToNatural;
  const sw = frameSize * scaleToNatural;
  const sh = frameSize * scaleToNatural;
  return {
    sx: Math.max(0, Math.min(state.naturalWidth - sw, sx)),
    sy: Math.max(0, Math.min(state.naturalHeight - sh, sy)),
    sw,
    sh,
  };
}

function canvasToBlob(
  canvas: HTMLCanvasElement,
  mime: string,
  quality?: number,
): Promise<Blob | null> {
  return new Promise((resolve) => {
    try {
      canvas.toBlob((blob) => resolve(blob), mime, quality);
    } catch {
      resolve(null);
    }
  });
}

export function renameAvatarFile(file: File, userId: number, timestamp?: number): File {
  const mime = file.type || 'image/png';
  const name = buildAvatarFilename(userId, mime, timestamp);
  return new File([file], name, { type: mime });
}

export async function exportCroppedAvatar(
  image: HTMLImageElement | null,
  state: CropState,
  userId: number,
  fallbackFile: File,
  frameSize: number = CROP_FRAME_SIZE,
  outputSize: number = AVATAR_OUTPUT_SIZE,
): Promise<File> {
  if (!image || state.naturalWidth <= 0 || state.naturalHeight <= 0) {
    return renameAvatarFile(fallbackFile, userId);
  }

  const canvas = document.createElement('canvas');
  canvas.width = outputSize;
  canvas.height = outputSize;
  const ctx = canvas.getContext('2d');
  if (!ctx) return renameAvatarFile(fallbackFile, userId);

  const { sx, sy, sw, sh } = computeSourceRect(state, frameSize);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(image, sx, sy, sw, sh, 0, 0, outputSize, outputSize);

  let blob = await canvasToBlob(canvas, 'image/webp', 0.92);
  if (!blob || blob.size === 0 || blob.type !== 'image/webp') {
    blob = await canvasToBlob(canvas, 'image/png');
  }
  if (!blob || blob.size === 0) {
    return renameAvatarFile(fallbackFile, userId);
  }

  const actualMime = blob.type || 'image/png';
  const filename = buildAvatarFilename(userId, actualMime);
  return new File([blob], filename, { type: actualMime });
}
