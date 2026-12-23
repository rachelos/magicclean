<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";
import { Coffee, Globe } from "@lucide/vue";

const SITE_URL = "https://magicclean.csol.store/";

const emit = defineEmits<{
  /** 仅关闭本次，下次启动仍会弹出 */
  (e: "close"): void;
  /** 点击「已赞助」：永久不再弹出 */
  (e: "tipped"): void;
}>();

/** 用系统默认浏览器打开官网；浏览器 dev 模式下回退 window.open */
async function openSite() {
  try {
    await openUrl(SITE_URL);
  } catch {
    window.open(SITE_URL, "_blank");
  }
}
</script>

<template>
  <div class="donation-mask" @click.self="emit('close')">
    <div class="donation-dialog">
      <div class="donation-title">
        <Coffee :size="17" style="color: var(--accent)" />
        喜欢 MagicClean？
      </div>
      <div class="donation-desc">
        如果它帮你省下了时间，欢迎扫码赞赏，支持开发者持续更新
      </div>
      <img class="donation-img" src="https://magicclean.csol.store/donation.jpg" alt="赞赏码" />
      <div class="donation-actions">
        <button class="btn donation-btn" @click="emit('close')">关闭</button>
        <button class="btn btn-primary donation-btn" @click="emit('tipped')">
          已赞助
        </button>
      </div>
      <a class="donation-site" :href="SITE_URL" @click.prevent="openSite">
        <Globe :size="13" />
        官网：magicclean.csol.store
      </a>
    </div>
  </div>
</template>

<style scoped>
.donation-mask {
  position: fixed;
  inset: 0;
  z-index: 1000;
  background: rgba(10, 12, 16, 0.72);
  display: flex;
  align-items: center;
  justify-content: center;
}

.donation-dialog {
  background: var(--bg-card);
  border: 1px solid var(--border);
  border-radius: 14px;
  padding: 22px 26px;
  width: 340px;
  text-align: center;
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5);
}

.donation-title {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  font-size: 16px;
  font-weight: 700;
  margin-bottom: 6px;
}

.donation-desc {
  font-size: 12px;
  color: var(--text-dim);
  line-height: 1.6;
  margin-bottom: 14px;
}

.donation-img {
  width: 240px;
  height: 240px;
  object-fit: contain;
  border-radius: 8px;
  background: #fff;
  padding: 6px;
  margin-bottom: 16px;
}

.donation-actions {
  display: flex;
  gap: 10px;
}

.donation-btn {
  flex: 1;
  justify-content: center;
}

.donation-site {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  margin-top: 12px;
  font-size: 12px;
  color: var(--text-dim);
  text-decoration: none;
  transition: color 0.15s;
}

.donation-site:hover {
  color: var(--accent);
}
</style>