<script setup lang="ts">
import {
  ChartPie,
  File,
  Folder,
  FolderOpen,
  FolderTree,
  FolderUp,
  MapPin,
} from "@lucide/vue";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { api, onProgress, type UnlistenFn } from "../api";
import ProgressBar from "../components/ProgressBar.vue";
import { squarify, type TreemapRect } from "../utils/treemap";
import type { ProgressEvent, UsageNode } from "../types";
import { defaultRoot, getOS } from "../utils/platform";
import { formatBytes, percent } from "../utils/format";

const path = ref("C:\\");
const os = ref("windows");
const pathPlaceholder = computed(() =>
  os.value === "windows" ? "例如 C:\\Users 或 D:\\" : "例如 /home/用户名 或 /",
);
const maxDepth = ref(3);
const maxNodes = ref(2000);
const root = ref<UsageNode | null>(null);
const scanning = ref(false);
const progress = ref<ProgressEvent | null>(null);
const error = ref("");
const expanded = ref<Record<string, boolean>>({});
const tooltip = ref<{ x: number; y: number; node: UsageNode } | null>(null);
const containerRef = ref<HTMLDivElement | null>(null);
let unlisten: UnlistenFn | null = null;

const TM_H = 420;
const tmW = ref(900);
let resizeObserver: ResizeObserver | null = null;

onMounted(async () => {
  os.value = await getOS();
  path.value = defaultRoot(os.value);
  unlisten = await onProgress((e) => {
    if (e.phase === "usage") progress.value = { ...e };
  });
});
onUnmounted(() => {
  unlisten?.();
  resizeObserver?.disconnect();
});

// 树图容器渲染后（root 非空）再绑定宽度监听
watch(
  () => root.value !== null,
  async (has) => {
    if (!has || resizeObserver) return;
    await nextTick();
    if (containerRef.value) {
      resizeObserver = new ResizeObserver((entries) => {
        const w = entries[0]?.contentRect.width;
        if (w && w > 100) tmW.value = Math.floor(w);
      });
      resizeObserver.observe(containerRef.value);
      tmW.value = Math.floor(containerRef.value.clientWidth) || tmW.value;
    }
  },
);

// 树图当前聚焦节点：null 表示显示根目录的子项；点击目录色块可逐级下钻
const focusPath = ref<string | null>(null);

// 根到聚焦节点的路径链（含根本身），用于面包屑导航
const focusChain = computed<UsageNode[]>(() => {
  const r = root.value;
  const target = focusPath.value;
  if (!r || !target) return [];
  const chain: UsageNode[] = [];
  const walk = (n: UsageNode): boolean => {
    chain.push(n);
    if (n.path === target) return true;
    for (const c of n.children) {
      if (walk(c)) return true;
    }
    chain.pop();
    return false;
  };
  return walk(r) ? chain : [];
});

const focusNode = computed<UsageNode | null>(() => {
  const r = root.value;
  if (!r) return null;
  const chain = focusChain.value;
  return chain.length ? chain[chain.length - 1] : r;
});

// 树图数据：聚焦节点的子节点（若无子节点则节点自身）
const tmInputs = computed(() => {
  const n = focusNode.value;
  if (!n) return [];
  const kids = n.children.length > 0 ? n.children : [n];
  return kids.map((node) => ({ node, size: node.size, depth: 1 }));
});

const tmRects = computed<TreemapRect[]>(() => squarify(tmInputs.value, tmW.value, TM_H));

// 颜色：每个顶层节点一个色相，子级微调亮度
const HUES = [28, 200, 150, 340, 260, 45, 180, 10, 120, 300, 60, 220];
function cellColor(index: number): string {
  const hue = HUES[index % HUES.length];
  return `hsl(${hue}, 55%, 38%)`;
}

// 扁平化树列表
interface FlatNode {
  node: UsageNode;
  depth: number;
  hasChildren: boolean;
  parentPath: string;
}

const flatNodes = computed<FlatNode[]>(() => {
  const out: FlatNode[] = [];
  if (!root.value) return out;
  const walk = (n: UsageNode, depth: number, parentPath: string) => {
    const hasChildren = n.is_dir && n.children.length > 0;
    out.push({ node: n, depth, hasChildren, parentPath });
    if (hasChildren && expanded.value[n.path]) {
      for (const c of n.children) walk(c, depth + 1, n.path);
    }
  };
  walk(root.value, 0, "");
  return out;
});

const maxSize = computed(() => {
  if (!root.value) return 1;
  return Math.max(...root.value.children.map((c) => c.size), root.value.size, 1);
});

async function doScan(targetPath?: string) {
  const p = (targetPath ?? path.value).trim();
  if (!p) {
    error.value = "请输入路径";
    return;
  }
  path.value = p;
  scanning.value = true;
  error.value = "";
  progress.value = { phase: "usage", current: 0, total: 0, message: "准备分析…" };
  try {
    root.value = await api.scanDiskUsage(p, maxDepth.value, maxNodes.value);
    focusPath.value = null;
    expanded.value = {};
    if (root.value.is_dir) expanded.value[root.value.path] = true;
  } catch (e) {
    error.value = String(e);
  } finally {
    scanning.value = false;
    progress.value = null;
  }
}

function toggle(n: UsageNode) {
  if (n.is_dir && n.children.length > 0) {
    expanded.value[n.path] = !expanded.value[n.path];
  }
}

function onCellClick(rect: TreemapRect) {
  const n = rect.input.node;
  if (!n.is_dir) return;
  if (n.children.length > 0) {
    // 已有子级数据：前端直接展开（缩放到该目录的子项），无需重新扫描
    focusPath.value = n.path;
  } else {
    // 已达扫描深度上限：重新扫描该目录以获取更深一层数据
    doScan(n.path);
  }
}

function setFocus(p: string) {
  focusPath.value = p;
}

function goUp() {
  const chain = focusChain.value;
  focusPath.value = chain.length >= 2 ? chain[chain.length - 2].path : null;
}

function showTip(ev: MouseEvent, node: UsageNode) {
  tooltip.value = { x: ev.clientX + 14, y: ev.clientY + 10, node };
}
function hideTip() {
  tooltip.value = null;
}
</script>

<template>
  <div class="view">
    <div class="page-header">
      <div class="page-title">磁盘分析</div>
      <div class="page-desc">树图 + 目录树直观展示空间都被什么占用了；点击色块可逐级展开</div>
    </div>
    <div class="page-body">
      <div class="card">
        <div class="form-row">
          <div class="form-field" style="flex: 1">
            <label>分析路径</label>
            <input v-model="path" class="input input-wide" :placeholder="pathPlaceholder" />
          </div>
          <div class="form-field">
            <label>层级</label>
            <input v-model.number="maxDepth" class="input input-num" type="number" min="1" max="8" />
          </div>
          <div class="form-field">
            <label>节点上限</label>
            <input v-model.number="maxNodes" class="input input-num" type="number" min="100" max="20000" />
          </div>
          <button class="btn btn-primary" :disabled="scanning" @click="doScan()">
            <ChartPie v-if="!scanning" :size="14" />
            <span>{{ scanning ? "分析中…" : "分析" }}</span>
          </button>
        </div>
        <ProgressBar :event="progress" />
        <div v-if="error" class="notice notice-warn">{{ error }}</div>
      </div>

      <template v-if="root">
        <div class="card">
          <div class="flex-between mb-10">
            <div class="card-title" style="margin: 0">
              <MapPin :size="15" />
              <template v-if="focusChain.length">
                <template v-for="(n, i) in focusChain" :key="n.path">
                  <span
                    class="crumb"
                    :class="{ current: i === focusChain.length - 1 }"
                    :title="n.path"
                    @click="setFocus(n.path)"
                    >{{ n.name }}</span
                  >
                  <span v-if="i < focusChain.length - 1" class="text-faint"> / </span>
                </template>
              </template>
              <template v-else>{{ root.name }}</template>
              <span class="text-dim" style="font-weight: 400">
                {{ formatBytes(focusNode?.size ?? root.size) }}
              </span>
            </div>
            <div style="display: flex; gap: 8px; align-items: center">
              <button v-if="focusChain.length" class="btn btn-sm" @click="goUp">
                <FolderUp :size="14" />
                返回上级
              </button>
              <span v-if="focusNode && focusNode.children.length" class="text-faint" style="font-size: 12px">
                {{ focusNode.children.length }} 个子项（按大小排序，点击目录色块展开）
              </span>
            </div>
          </div>
          <div ref="containerRef" class="treemap" :style="{ height: TM_H + 'px' }">
            <div
              v-for="(r, i) in tmRects"
              :key="r.input.node.path + i"
              class="tm-cell"
              :style="{
                left: r.x + 'px',
                top: r.y + 'px',
                width: Math.max(r.w - 2, 0) + 'px',
                height: Math.max(r.h - 2, 0) + 'px',
                background: cellColor(i),
              }"
              :title="
                r.input.node.is_dir
                  ? r.input.node.children.length
                    ? '点击展开该目录'
                    : '点击深入扫描该目录'
                  : r.input.node.path
              "
              @click="onCellClick(r)"
              @mouseenter="showTip($event, r.input.node)"
              @mousemove="showTip($event, r.input.node)"
              @mouseleave="hideTip"
            >
              <span v-if="r.w > 54 && r.h > 22" class="tm-label">
                {{ r.input.node.name }}<br />
                <span style="opacity: 0.85">{{ formatBytes(r.input.node.size) }}</span>
              </span>
            </div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <FolderTree :size="15" />
            目录树
          </div>
          <div class="tree-list">
            <div v-for="fn in flatNodes" :key="fn.node.path" class="tree-node" :style="{ paddingLeft: 8 + fn.depth * 18 + 'px' }" @click="toggle(fn.node)">
              <span class="tree-toggle">{{ fn.hasChildren ? (expanded[fn.node.path] ? "▼" : "▶") : "" }}</span>
              <component
                :is="fn.node.is_dir ? Folder : File"
                :class="fn.node.is_dir ? 'ico-dir' : 'ico-file'"
                :size="14"
              />
              <span class="tree-name" :title="fn.node.path">{{ fn.node.name }}</span>
              <div style="width: 120px; margin-right: 10px">
                <div class="tree-bar" :style="{ width: Math.max((fn.node.size / maxSize) * 100, 1) + '%' }"></div>
              </div>
              <span class="tree-size">{{ formatBytes(fn.node.size) }}</span>
              <button
                v-if="!fn.node.is_dir"
                class="btn btn-sm"
                style="margin-left: 8px"
                @click.stop="api.reveal(fn.node.path).catch(() => {})"
                title="打开所在位置"
              >
                <FolderOpen :size="14" />
              </button>
            </div>
          </div>
        </div>
      </template>

      <div
        v-if="tooltip"
        class="tm-tooltip"
        :style="{ left: tooltip.x + 'px', top: tooltip.y + 'px' }"
      >
        <div style="font-weight: 700; margin-bottom: 4px">{{ tooltip.node.name }}</div>
        <div class="text-dim mono" style="font-size: 11px; word-break: break-all">{{ tooltip.node.path }}</div>
        <div style="margin-top: 4px">
          {{ formatBytes(tooltip.node.size) }}
          <span v-if="focusNode" class="text-faint">
            · 占上级 {{ percent(tooltip.node.size, focusNode.size) }}%
          </span>
          <span v-if="tooltip.node.is_dir" class="text-faint"> · {{ tooltip.node.children.length }} 个子项</span>
        </div>
      </div>
    </div>
  </div>
</template>