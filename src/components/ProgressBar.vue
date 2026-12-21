<script setup lang="ts">
import { computed } from "vue";
import type { ProgressEvent } from "../types";

const props = defineProps<{ event: ProgressEvent | null }>();

const percentVal = computed(() => {
  const e = props.event;
  if (!e || e.total <= 0) return null;
  return Math.min(100, Math.round((e.current / e.total) * 100));
});
</script>

<template>
  <div v-if="event" class="progress-wrap">
    <div class="progress-track">
      <div
        class="progress-fill"
        :class="{ indeterminate: percentVal === null }"
        :style="percentVal !== null ? { width: percentVal + '%' } : {}"
      ></div>
    </div>
    <div class="progress-msg">
      <span v-if="percentVal !== null">[{{ percentVal }}%] </span>
      {{ event.message }}
    </div>
  </div>
</template>