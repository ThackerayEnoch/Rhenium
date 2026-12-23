<script setup lang="ts">
import { shallowRef } from 'vue';
import Button from 'primevue/button';
import Dialog from 'primevue/dialog';
import FileUpload, { type FileUploadSelectEvent } from 'primevue/fileupload';
import { useNotify } from '@/shared/notify';
import type { Testcase } from '@/features/admin/problemApi';
import type { useTestcases } from '@/features/admin/testcases';

const { manager, row } = defineProps<{ manager: ReturnType<typeof useTestcases>; row: Testcase }>();
const emit = defineEmits<{ close: [] }>();
const { busy } = manager.action;
const notify = useNotify();
const sides = [
  { label: '输入文件', suffix: '.in', selected: shallowRef<File>(), picker: shallowRef<unknown>() },
  {
    label: '输出文件',
    suffix: '.out',
    selected: shallowRef<File>(),
    picker: shallowRef<unknown>(),
  },
] as const;

function select(side: (typeof sides)[number], event: FileUploadSelectEvent) {
  const file: unknown = Array.isArray(event.files) ? event.files[0] : event.files;
  if (!(file instanceof File)) {
    notify.error(`请选择 ${side.suffix} 文件。`);
    return;
  }
  side.selected.value = file;
  const picker = side.picker.value;
  if (
    picker &&
    typeof picker === 'object' &&
    'clear' in picker &&
    typeof picker.clear === 'function'
  ) {
    picker.clear();
  }
}

async function submit() {
  const [input, output] = sides;
  if (await manager.replace(row, input.selected.value ?? null, output.selected.value ?? null)) {
    emit('close');
  }
}
</script>

<template>
  <Dialog
    :visible="true"
    header="替换测试点文件"
    modal
    :closable="!busy"
    :close-on-escape="!busy"
    :style="{ width: 'min(28rem, calc(100vw - 2rem))' }"
    @update:visible="emit('close')"
  >
    <div class="grid gap-4">
      <div v-for="side in sides" :key="side.suffix" class="flex flex-wrap items-center gap-2">
        <FileUpload
          :ref="(instance) => (side.picker.value = instance)"
          mode="basic"
          :auto="false"
          customUpload
          :accept="side.suffix"
          :choose-label="`选择${side.label}`"
          :disabled="busy"
          @select="select(side, $event)"
        />
        <span v-if="side.selected.value" class="min-w-0 break-all" role="status">{{
          side.selected.value.name
        }}</span>
        <Button
          v-if="side.selected.value"
          type="button"
          :label="`清空${side.label}`"
          severity="secondary"
          text
          :disabled="busy"
          @click="side.selected.value = undefined"
        />
      </div>
    </div>
    <template #footer>
      <Button label="取消" severity="secondary" :disabled="busy" @click="emit('close')" />
      <Button
        label="确认"
        :loading="busy"
        :disabled="!sides.some((side) => side.selected.value)"
        @click="submit"
      />
    </template>
  </Dialog>
</template>
