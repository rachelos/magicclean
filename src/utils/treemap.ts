// Squarified Treemap 布局算法（Bruls / Huizing / van Wijk）
import type { UsageNode } from "../types";

export interface TreemapInput {
  node: UsageNode;
  size: number;
  depth: number;
}

export interface TreemapRect {
  x: number;
  y: number;
  w: number;
  h: number;
  input: TreemapInput;
}

interface AreaItem {
  area: number;
  input: TreemapInput;
}

function worstRatio(areas: number[], side: number): number {
  if (areas.length === 0 || side <= 0) return Infinity;
  const sum = areas.reduce((s, a) => s + a, 0);
  if (sum <= 0) return Infinity;
  const maxA = Math.max(...areas);
  const minA = Math.min(...areas.filter((a) => a > 0));
  if (!Number.isFinite(minA) || minA <= 0) return Infinity;
  const s2 = sum * sum;
  const side2 = side * side;
  return Math.max((side2 * maxA) / s2, s2 / (side2 * minA));
}

function placeRow(
  row: AreaItem[],
  rect: { x: number; y: number; w: number; h: number },
  out: TreemapRect[],
): void {
  const sum = row.reduce((s, r) => s + r.area, 0);
  if (sum <= 0) return;
  if (rect.w >= rect.h) {
    // 沿左侧竖直排列一行
    const thickness = sum / rect.h;
    let yy = rect.y;
    for (const it of row) {
      const hh = it.area / thickness;
      out.push({ x: rect.x, y: yy, w: thickness, h: hh, input: it.input });
      yy += hh;
    }
    rect.x += thickness;
    rect.w -= thickness;
  } else {
    // 沿顶部水平排列一行
    const thickness = sum / rect.w;
    let xx = rect.x;
    for (const it of row) {
      const ww = it.area / thickness;
      out.push({ x: xx, y: rect.y, w: ww, h: thickness, input: it.input });
      xx += ww;
    }
    rect.y += thickness;
    rect.h -= thickness;
  }
}

/** 对一组节点做 squarified 布局 */
export function squarify(
  inputs: TreemapInput[],
  width: number,
  height: number,
): TreemapRect[] {
  const valid = inputs.filter((i) => i.size > 0);
  const total = valid.reduce((s, i) => s + i.size, 0);
  if (total <= 0 || width <= 0 || height <= 0) return [];

  const sorted = [...valid].sort((a, b) => b.size - a.size);
  const scale = (width * height) / total;
  let queue: AreaItem[] = sorted.map((i) => ({ area: i.size * scale, input: i }));

  const out: TreemapRect[] = [];
  const rect = { x: 0, y: 0, w: width, h: height };
  let row: AreaItem[] = [];

  while (queue.length > 0) {
    const item = queue.shift()!;
    if (row.length === 0) {
      row.push(item);
      continue;
    }
    const side = Math.min(rect.w, rect.h);
    const curAreas = row.map((r) => r.area);
    const newAreas = [...curAreas, item.area];
    if (worstRatio(newAreas, side) <= worstRatio(curAreas, side)) {
      row.push(item);
    } else {
      placeRow(row, rect, out);
      row = [item];
    }
  }
  if (row.length > 0) placeRow(row, rect, out);
  return out;
}