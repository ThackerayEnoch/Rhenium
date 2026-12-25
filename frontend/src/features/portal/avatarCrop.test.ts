import { expect, it } from 'vite-plus/test';
import {
  buildAvatarFilename,
  clampCropOffset,
  computeCoverSize,
  computeSourceRect,
  extensionForMime,
  renameAvatarFile,
} from './avatarCrop';

it('computes cover dimensions for landscape, portrait, and square images', () => {
  expect(computeCoverSize(1600, 800, 280)).toEqual({ width: 560, height: 280 });
  expect(computeCoverSize(800, 1600, 280)).toEqual({ width: 280, height: 560 });
  expect(computeCoverSize(600, 600, 280)).toEqual({ width: 280, height: 280 });
});

it('clamps pan offsets so the crop frame always stays covered', () => {
  // Base 560x280 at zoom 1 -> horizontal pan room is +/- 140, vertical is 0
  expect(clampCropOffset(300, 50, 560, 280, 1, 280)).toEqual({ offsetX: 140, offsetY: 0 });
  expect(clampCropOffset(-300, -50, 560, 280, 1, 280)).toEqual({ offsetX: -140, offsetY: 0 });
  // Base 280x280 at zoom 2 -> display 560x560 -> pan room is +/- 140 on both axes
  expect(clampCropOffset(200, -200, 280, 280, 2, 280)).toEqual({ offsetX: 140, offsetY: -140 });
});

it('maps centered and shifted crop frames to exact natural image source rectangles', () => {
  // Landscape 1600x800 centered at zoom 1 -> square 800x800 starting at x=400
  expect(
    computeSourceRect(
      { naturalWidth: 1600, naturalHeight: 800, zoom: 1, offsetX: 0, offsetY: 0 },
      280,
    ),
  ).toEqual({ sx: 400, sy: 0, sw: 800, sh: 800 });

  // Panning right (+140px) shifts the crop window to the left edge (sx = 0)
  expect(
    computeSourceRect(
      { naturalWidth: 1600, naturalHeight: 800, zoom: 1, offsetX: 140, offsetY: 0 },
      280,
    ),
  ).toEqual({ sx: 0, sy: 0, sw: 800, sh: 800 });
});

it('generates safe frontend-renamed filenames matching MIME type', () => {
  expect(extensionForMime('image/webp')).toBe('webp');
  expect(extensionForMime('image/png')).toBe('png');
  expect(extensionForMime('image/jpeg; charset=binary')).toBe('jpg');
  expect(extensionForMime('image/gif')).toBe('gif');

  expect(buildAvatarFilename(7, 'image/webp', 1766654900123)).toBe('avatar-7-1766654900123.webp');
  expect(buildAvatarFilename(42, 'image/png', 1766654900123)).toBe('avatar-42-1766654900123.png');

  const raw = new File(['abc'], '我的 矩形 头像 (1).png', { type: 'image/png' });
  const renamed = renameAvatarFile(raw, 7, 1766654900123);
  expect(renamed.name).toBe('avatar-7-1766654900123.png');
  expect(renamed.type).toBe('image/png');
});
