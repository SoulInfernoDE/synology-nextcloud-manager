<script lang="ts">
  import type { Profile, SettingsArea } from '../api/types';
  import { t } from '../i18n.svelte';
  import { clone, useRecommendation } from '../lib/target';
  import { useState } from '../state.svelte';
  import Dialog from './Dialog.svelte';
  import PlanDialog from './PlanDialog.svelte';

  // Takes the manager's recommendation for some settings and shows the plan
  // for exactly that. Nothing is saved before the plan is applied: closing
  // the preview leaves the target as it was.

  let { keys, onclose }: { keys: string[]; onclose: () => void } = $props();
  const s = useState();
  let target = $state<{ profile: Profile; areas: SettingsArea[] } | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    void prepare();
  });

  async function prepare() {
    if (!s.selected || !s.detail?.profile) return;
    try {
      const report = await s.api.settingsReport(s.selected);
      const p = clone(s.detail.profile);
      const states = report.settings.filter((x) => keys.includes(x.key));
      for (const x of states) useRecommendation(p, report.recommended, x.key, x);
      target = { profile: p, areas: [...new Set(states.map((x) => x.area))] };
    } catch (e) {
      error = s.message(e);
    }
  }
</script>

{#if target}
  <PlanDialog findings={[]} profile={target.profile} areas={target.areas} {onclose} />
{:else}
  <Dialog title={t('improve-title')} {onclose}>
    {#if error}<p class="notice bad" role="alert">{error}</p>{:else}<p aria-busy="true">
        {t('loading')}
      </p>{/if}
  </Dialog>
{/if}
