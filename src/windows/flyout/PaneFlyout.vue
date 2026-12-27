<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, useTemplateRef } from 'vue'
import type { PowerAction } from '@/bindings/PowerAction'
import { powerAction, quitPane } from '@/composables/power'
import { onPanelShown } from './control'
import { useWallpaperGlass } from './useWallpaperGlass'

type Choice = PowerAction | 'quit'

interface Question {
  text: string
  confirm: string
}

// What closes the user's apps and cannot be taken back asks first. Lock and sleep are undone at
// once, and Pane comes back from Start.
const QUESTIONS: Partial<Record<Choice, Question>> = {
  restart: { text: 'Restart the computer?', confirm: 'Restart' },
  shutDown: { text: 'Shut down the computer?', confirm: 'Shut down' },
  signOut: { text: 'Sign out of Windows?', confirm: 'Sign out' },
}

const GROUPS: { choice: Choice; label: string }[][] = [
  [
    { choice: 'lock', label: 'Lock' },
    { choice: 'sleep', label: 'Sleep' },
  ],
  [
    { choice: 'restart', label: 'Restart…' },
    { choice: 'shutDown', label: 'Shut down…' },
    { choice: 'signOut', label: 'Sign out…' },
  ],
  [{ choice: 'quit', label: 'Quit Pane' }],
]

const glass = useWallpaperGlass()
const asking = ref<Choice | null>(null)
const question = computed(() => (asking.value ? QUESTIONS[asking.value] : undefined))
const menu = useTemplateRef('menu')
const cancel = useTemplateRef('cancel')

function choose(choice: Choice) {
  if (QUESTIONS[choice]) {
    asking.value = choice
    // The safe answer has the focus, so that Enter never ends the session by accident.
    void nextTick(() => cancel.value?.focus())
  } else {
    perform(choice)
  }
}

function perform(choice: Choice) {
  if (choice === 'quit') {
    quitPane()
  } else {
    powerAction(choice)
  }
}

function back() {
  asking.value = null
}

function confirmAsked() {
  if (asking.value) {
    perform(asking.value)
  }
}

function items(): HTMLElement[] {
  return [...(menu.value?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])]
}

// On the window and not on the list: a menu opened with the mouse has no focused entry yet, and
// the first arrow key picks one.
function move(event: KeyboardEvent) {
  const all = items()
  if (asking.value || all.length === 0) {
    return
  }
  const at = all.indexOf(document.activeElement as HTMLElement)
  const last = all.length - 1
  const target = {
    ArrowDown: at < last ? at + 1 : 0,
    ArrowUp: at > 0 ? at - 1 : last,
    Home: 0,
    End: last,
  }[event.key]
  if (target !== undefined) {
    event.preventDefault()
    all[target]?.focus()
  }
}

// The flyout outlives its closing for a while: a question left open must not greet the next
// opening. Hiding the page drops it, and showing the panel again does too, in case the page was
// never hidden.
function forgetQuestion() {
  if (document.visibilityState === 'hidden') {
    back()
  }
}

let stopListening: (() => void) | undefined
onMounted(() => {
  stopListening = onPanelShown(back)
  window.addEventListener('keydown', move)
  document.addEventListener('visibilitychange', forgetQuestion)
})
onUnmounted(() => {
  stopListening?.()
  window.removeEventListener('keydown', move)
  document.removeEventListener('visibilitychange', forgetQuestion)
})
</script>

<template>
  <section
    class="pane-menu flyout-panel"
    :class="glass.classes.value"
    :style="glass.style.value"
    aria-label="Pane menu"
  >
    <div
      v-if="question"
      class="pane-menu__question"
      role="alertdialog"
      :aria-label="question.text"
      aria-describedby="pane-menu-hint"
    >
      <p class="pane-menu__text">{{ question.text }}</p>
      <p id="pane-menu-hint" class="pane-menu__hint">Apps with unsaved work will ask first.</p>
      <div class="pane-menu__answers">
        <button ref="cancel" class="pane-menu__answer" @click="back">Cancel</button>
        <button class="pane-menu__answer pane-menu__answer--confirm" @click="confirmAsked">
          {{ question.confirm }}
        </button>
      </div>
    </div>
    <div v-else ref="menu" class="pane-menu__list" role="menu">
      <template v-for="(group, index) in GROUPS" :key="index">
        <hr v-if="index > 0" class="pane-menu__separator" />
        <button
          v-for="item in group"
          :key="item.choice"
          class="pane-menu__item"
          role="menuitem"
          @click="choose(item.choice)"
        >
          {{ item.label }}
        </button>
      </template>
    </div>
  </section>
</template>

<style scoped>
.pane-menu {
  display: flex;
  flex-direction: column;
  padding: var(--pane-menu-padding);
}

.pane-menu__list {
  display: flex;
  flex-direction: column;
}

.pane-menu__item {
  height: var(--pane-menu-row);
  padding: 0 10px;
  border: none;
  border-radius: var(--flyout-row-radius);
  background: none;
  color: inherit;
  font: inherit;
  font-size: var(--font-size);
  text-align: left;
  transition: background-color var(--motion-fast) var(--motion-ease);
}

.pane-menu__item:hover,
.pane-menu__answer:hover {
  background: var(--bar-button-hover);
}

.pane-menu__item:active,
.pane-menu__answer:active {
  background: var(--bar-button-active);
}

.pane-menu__item:focus-visible,
.pane-menu__answer:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: -2px;
}

.pane-menu__separator {
  height: 1px;
  margin: var(--pane-menu-separator-margin) 6px;
  border: none;
  background: color-mix(in srgb, currentColor 14%, transparent);
}

.pane-menu__question {
  display: flex;
  flex: 1;
  flex-direction: column;
  padding: var(--pane-menu-padding);
}

.pane-menu__text,
.pane-menu__hint {
  margin: 0;
}

.pane-menu__text {
  font-size: 14px;
  font-weight: 600;
}

.pane-menu__hint {
  margin-top: 6px;
  font-size: 12px;
  opacity: var(--text-secondary-opacity);
}

.pane-menu__answers {
  display: flex;
  gap: 8px;
  margin-top: auto;
}

.pane-menu__answer {
  flex: 1;
  height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: 8px;
  background: var(--control-tile);
  color: inherit;
  font: inherit;
  font-size: 12px;
  transition: background-color var(--motion-fast) var(--motion-ease);
}

.pane-menu__answer--confirm {
  font-weight: 600;
}
</style>
