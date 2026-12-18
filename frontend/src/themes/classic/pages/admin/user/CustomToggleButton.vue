<template>
  <button
    type="button"
    class="w-16 h-8 flex items-center justify-center rounded-md font-semibold text-xs transition-all"
    :class="modelValue ? 'bg-green-500 text-white' : 'bg-red-500 text-white'"
    @click="toggle"
  >
    {{ modelValue ? trueLabel : falseLabel }}
  </button>
</template>

<script setup lang="ts">
defineProps<{ modelValue: boolean; trueLabel: string; falseLabel: string }>();
const emit = defineEmits<{ change: [] }>();

function toggle() {
  emit('change');
}
</script>
