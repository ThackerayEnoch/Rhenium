<script setup lang="ts">
import { MdPreview } from 'md-editor-v3';
import 'md-editor-v3/lib/preview.css';
import { renderContestMarkdown } from '@/features/contests/markdown';
import { registerMarkdownPreview } from '../../components/markdownPreview';
import { layoutConfig } from '../../layout/layout';
defineProps<{ description: string }>();
registerMarkdownPreview('contest-intro', renderContestMarkdown);
</script>

<template>
  <div>
    <h1 class="text-gray-600 text-2xl dark:text-white">比赛简介</h1>
    <MdPreview
      id="contest-intro"
      no-mermaid
      no-katex
      no-highlight
      :theme="layoutConfig.darkTheme ? 'dark' : 'light'"
      :modelValue="description"
    />
  </div>
</template>
