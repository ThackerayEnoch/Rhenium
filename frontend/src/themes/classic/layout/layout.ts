import { computed, reactive, readonly } from 'vue';

export const layoutConfig = reactive({
  darkTheme: false,
  menuMode: 'static',
});

const layoutState = reactive({
  staticMenuDesktopInactive: true,
  overlayMenuActive: false,
  staticMenuMobileActive: false,
});

export function useLayout() {
  const executeDarkModeToggle = () => {
    layoutConfig.darkTheme = document.documentElement.classList.toggle('app-dark');
  };

  const toggleDarkMode = () => {
    if (!document.startViewTransition) {
      executeDarkModeToggle();
      return;
    }
    document.startViewTransition(executeDarkModeToggle);
  };

  const isDarkTheme = computed(() => layoutConfig.darkTheme);

  return {
    layoutConfig: readonly(layoutConfig),
    layoutState: readonly(layoutState),
    toggleDarkMode,
    isDarkTheme,
  };
}
