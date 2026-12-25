<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import Slider from 'primevue/slider';
import {
  AVATAR_OUTPUT_SIZE,
  CROP_FRAME_SIZE,
  MAX_AVATAR_ZOOM,
  MIN_AVATAR_ZOOM,
  clampCropOffset,
  computeCoverSize,
  exportCroppedAvatar,
} from '@/features/portal/avatarCrop';

const props = defineProps<{
  visible: boolean;
  previewUrl: string | null;
  file: File | null;
  userId: number;
  uploading: boolean;
  disabled: boolean;
}>();

const emit = defineEmits<{
  cancel: [];
  reselect: [];
  confirm: [file: File];
}>();

const imgRef = ref<HTMLImageElement>();
const naturalWidth = ref(0);
const naturalHeight = ref(0);
const zoomPercent = ref(100);
const offsetX = ref(0);
const offsetY = ref(0);
const dragging = ref(false);
const exporting = ref(false);

let pointerId: number | null = null;
let dragStartX = 0;
let dragStartY = 0;
let originOffsetX = 0;
let originOffsetY = 0;

const zoom = computed(() => zoomPercent.value / 100);
const baseSize = computed(() =>
  computeCoverSize(naturalWidth.value, naturalHeight.value, CROP_FRAME_SIZE),
);
const busy = computed(() => props.uploading || exporting.value);

function resetView() {
  zoomPercent.value = 100;
  offsetX.value = 0;
  offsetY.value = 0;
}

watch(
  () => props.previewUrl,
  () => {
    naturalWidth.value = 0;
    naturalHeight.value = 0;
    resetView();
  },
);

watch(zoom, (nextZoom) => {
  const clamped = clampCropOffset(
    offsetX.value,
    offsetY.value,
    baseSize.value.width,
    baseSize.value.height,
    nextZoom,
    CROP_FRAME_SIZE,
  );
  offsetX.value = clamped.offsetX;
  offsetY.value = clamped.offsetY;
});

function onImageLoad(event: Event) {
  const target = event.currentTarget;
  if (!(target instanceof HTMLImageElement)) return;
  naturalWidth.value = target.naturalWidth;
  naturalHeight.value = target.naturalHeight;
  resetView();
}

function imageStyle(frameSize: number) {
  const ratio = frameSize / CROP_FRAME_SIZE;
  const width = baseSize.value.width * zoom.value * ratio;
  const height = baseSize.value.height * zoom.value * ratio;
  return {
    width: `${width}px`,
    height: `${height}px`,
    transform: `translate(-50%, -50%) translate(${offsetX.value * ratio}px, ${offsetY.value * ratio}px)`,
  };
}

function onPointerDown(event: PointerEvent) {
  if (busy.value) return;
  const target = event.currentTarget;
  if (!(target instanceof HTMLElement)) return;
  dragging.value = true;
  pointerId = event.pointerId;
  dragStartX = event.clientX;
  dragStartY = event.clientY;
  originOffsetX = offsetX.value;
  originOffsetY = offsetY.value;
  target.setPointerCapture?.(event.pointerId);
}

function onPointerMove(event: PointerEvent) {
  if (!dragging.value || pointerId !== event.pointerId) return;
  const dx = event.clientX - dragStartX;
  const dy = event.clientY - dragStartY;
  const clamped = clampCropOffset(
    originOffsetX + dx,
    originOffsetY + dy,
    baseSize.value.width,
    baseSize.value.height,
    zoom.value,
    CROP_FRAME_SIZE,
  );
  offsetX.value = clamped.offsetX;
  offsetY.value = clamped.offsetY;
}

function onPointerUp(event: PointerEvent) {
  if (pointerId !== event.pointerId) return;
  dragging.value = false;
  pointerId = null;
}

function adjustZoom(delta: number) {
  const min = Math.round(MIN_AVATAR_ZOOM * 100);
  const max = Math.round(MAX_AVATAR_ZOOM * 100);
  zoomPercent.value = Math.min(max, Math.max(min, zoomPercent.value + delta));
}

function onWheel(event: WheelEvent) {
  if (busy.value) return;
  adjustZoom(event.deltaY < 0 ? 10 : -10);
}

async function confirmUpload() {
  if (!props.file || busy.value || props.disabled) return;
  exporting.value = true;
  try {
    const croppedFile = await exportCroppedAvatar(
      imgRef.value ?? null,
      {
        naturalWidth: naturalWidth.value,
        naturalHeight: naturalHeight.value,
        zoom: zoom.value,
        offsetX: offsetX.value,
        offsetY: offsetY.value,
      },
      props.userId,
      props.file,
      CROP_FRAME_SIZE,
      AVATAR_OUTPUT_SIZE,
    );
    emit('confirm', croppedFile);
  } finally {
    exporting.value = false;
  }
}
</script>

<template>
  <Dialog
    :visible="visible"
    append-to="self"
    header="调整头像"
    modal
    :draggable="false"
    :closable="!busy"
    :close-on-escape="!busy"
    class="max-w-[calc(100vw-2rem)]"
    :style="{ width: '37rem' }"
    :close-button-props="{
      'aria-label': '关闭',
      severity: 'secondary',
      text: true,
      rounded: true,
    }"
    @update:visible="
      (next) => {
        if (!next && !busy) emit('cancel');
      }
    "
  >
    <div v-if="previewUrl" class="space-y-5">
      <div class="grid items-start gap-5 sm:grid-cols-[280px_minmax(0,1fr)]">
        <!-- Interactive Square Crop Stage -->
        <div class="flex flex-col items-center gap-2.5">
          <div
            class="relative touch-none select-none overflow-hidden rounded-xl border border-surface-200 bg-surface-950 dark:border-surface-700"
            :class="dragging ? 'cursor-grabbing' : 'cursor-grab'"
            :style="{ width: `${CROP_FRAME_SIZE}px`, height: `${CROP_FRAME_SIZE}px` }"
            role="application"
            aria-label="头像裁剪画布"
            @pointerdown="onPointerDown"
            @pointermove="onPointerMove"
            @pointerup="onPointerUp"
            @pointercancel="onPointerUp"
            @wheel.prevent="onWheel"
          >
            <img
              ref="imgRef"
              :src="previewUrl"
              alt="头像预览"
              draggable="false"
              class="pointer-events-none absolute left-1/2 top-1/2 max-w-none select-none"
              :style="imageStyle(CROP_FRAME_SIZE)"
              @load="onImageLoad"
            />
            <!-- Circular Spotlight Mask -->
            <div
              class="pointer-events-none absolute inset-0 rounded-full ring-2 ring-white/85"
              style="box-shadow: 0 0 0 9999px rgba(9, 9, 11, 0.56)"
              aria-hidden="true"
            />
            <!-- Subtle Crosshair Guides while Dragging -->
            <div
              v-if="dragging"
              class="pointer-events-none absolute inset-0 grid grid-cols-3 grid-rows-3 opacity-45"
              aria-hidden="true"
            >
              <div v-for="cell in 9" :key="cell" class="border-[0.5px] border-white/60" />
            </div>
          </div>
          <p class="text-xs text-muted-color">拖拽调整裁剪位置 · 滚轮或滑块缩放</p>
        </div>

        <!-- Live Circular Previews & Zoom Controls -->
        <div class="flex min-w-0 flex-col gap-4">
          <div
            class="rounded-xl border border-surface-200/80 bg-surface-50/70 p-3.5 dark:border-surface-800 dark:bg-surface-800/40"
          >
            <p class="mb-3 text-xs font-semibold text-color">实时效果预览</p>
            <div class="flex items-end gap-4">
              <div class="flex flex-col items-center gap-1.5">
                <div
                  class="relative h-16 w-16 overflow-hidden rounded-full border-2 border-surface-200 bg-surface-900 dark:border-surface-700"
                  aria-hidden="true"
                >
                  <img
                    :src="previewUrl"
                    alt=""
                    draggable="false"
                    class="pointer-events-none absolute left-1/2 top-1/2 max-w-none select-none"
                    :style="imageStyle(64)"
                  />
                </div>
                <span class="text-[11px] text-muted-color">主页</span>
              </div>
              <div class="flex flex-col items-center gap-1.5">
                <div
                  class="relative h-9 w-9 overflow-hidden rounded-full border border-surface-200 bg-surface-900 dark:border-surface-700"
                  aria-hidden="true"
                >
                  <img
                    :src="previewUrl"
                    alt=""
                    draggable="false"
                    class="pointer-events-none absolute left-1/2 top-1/2 max-w-none select-none"
                    :style="imageStyle(36)"
                  />
                </div>
                <span class="text-[11px] text-muted-color">顶栏 / 榜单</span>
              </div>
            </div>
          </div>

          <div
            class="space-y-3 rounded-xl border border-surface-200/80 bg-surface-50/70 p-3.5 dark:border-surface-800 dark:bg-surface-800/40"
          >
            <div class="flex items-center justify-between text-xs">
              <span class="font-semibold text-color">缩放比例</span>
              <span class="font-medium text-muted-color tabular-nums">{{ zoomPercent }}%</span>
            </div>
            <div class="flex items-center gap-2">
              <Button
                type="button"
                icon="pi pi-minus"
                aria-label="缩小"
                text
                rounded
                size="small"
                severity="secondary"
                :disabled="busy || zoomPercent <= 100"
                @click="adjustZoom(-15)"
              />
              <Slider
                v-model="zoomPercent"
                :min="100"
                :max="300"
                :step="1"
                :disabled="busy"
                aria-label="头像缩放比例"
                class="flex-1"
              />
              <Button
                type="button"
                icon="pi pi-plus"
                aria-label="放大"
                text
                rounded
                size="small"
                severity="secondary"
                :disabled="busy || zoomPercent >= 300"
                @click="adjustZoom(15)"
              />
            </div>
            <div class="flex justify-end">
              <Button
                type="button"
                label="重置位置"
                icon="pi pi-refresh"
                text
                size="small"
                severity="secondary"
                class="!px-2 !py-1 !text-xs"
                :disabled="busy || (zoomPercent === 100 && offsetX === 0 && offsetY === 0)"
                @click="resetView"
              />
            </div>
          </div>

          <div v-if="file" class="space-y-1 text-xs text-muted-color">
            <p class="truncate">原文件：{{ file.name }}</p>
            <p>裁剪输出：512×512 正方形，上传前自动安全重命名</p>
          </div>
        </div>
      </div>

      <div
        class="flex flex-wrap items-center justify-between gap-2 border-t border-surface-200/80 pt-4 dark:border-surface-800"
      >
        <Button
          type="button"
          label="重新选择"
          icon="pi pi-folder-open"
          text
          size="small"
          severity="secondary"
          :disabled="busy || disabled"
          @click="emit('reselect')"
        />
        <div class="flex items-center gap-2">
          <Button
            type="button"
            label="取消"
            severity="secondary"
            outlined
            size="small"
            :disabled="busy"
            @click="emit('cancel')"
          />
          <Button
            type="button"
            label="上传头像"
            icon="pi pi-upload"
            size="small"
            :loading="busy"
            :disabled="busy || disabled"
            @click="confirmUpload"
          />
        </div>
      </div>
    </div>
  </Dialog>
</template>
