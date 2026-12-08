<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';

  let message = $state('');

  onMount(() => {
    invoke<string>('hello_world')
      .then((response) => {
        message = response;
      })
      .catch((error) => {
        console.error('Failed to load the greeting:', error);
      });
  });
</script>

{message}
