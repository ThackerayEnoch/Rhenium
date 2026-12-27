import { useNotify } from '@/shared/notify';
import { computed, nextTick, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError, isAuthHandled } from '@/api/errors';
import { useRegistrationPolicy } from '@/features/policy/queries';
import { useAuthSession } from './injection';
import { authErrorMessage } from './messages';
import { safeReturnPath } from './session';
import { redirectLegacySessionToSiteRoot } from './sessionRedirect';

export function useLoginForm() {
  const auth = useAuthSession();
  const notify = useNotify();
  const route = useRoute();
  const router = useRouter();
  const username = ref('');
  const password = ref('');
  const policy = useRegistrationPolicy();
  const registration = policy.state('allow_register');
  const legacy = policy.state('allow_legacy_login');
  const allowRegister = computed(() => registration.value === 'open');
  const allowLegacyLogin = computed(() => legacy.value === 'open');
  const submitting = ref<'password' | 'legacy'>();
  if (route.query.passwordChanged === '1') notify.success('密码已更新，请使用新密码登录。');

  async function signIn(method: 'password' | 'legacy', login: () => Promise<boolean>) {
    submitting.value = method;
    try {
      if (!(await login())) return;
      password.value = '';
      const redirect = safeReturnPath(route.query.redirect);
      if (
        auth.state.status === 'first-password' ||
        auth.state.user?.password_initialized === false
      ) {
        await router.replace({
          name: 'ChangePassword',
          query: redirect ? { redirect } : undefined,
        });
      } else {
        notify.success('登录成功。');
        await router.replace(redirect ?? '/');
      }
    } catch (error) {
      if (isAuthHandled(error)) return;
      if (method === 'legacy' && error instanceof ApiError && error.status === 401) {
        notify.error('旧系统登录已失效，请先登录旧系统。');
        redirectLegacySessionToSiteRoot(router);
      } else {
        notify.error(authErrorMessage(error, 'login'));
      }
    } finally {
      submitting.value = undefined;
    }
  }

  function submit() {
    if (submitting.value) return;
    const name = username.value.trim();
    if (!name || !password.value) {
      notify.error('请输入用户名和密码。');
      return;
    }
    return signIn('password', () => auth.login({ username: name, password: password.value }));
  }

  function legacyLogin() {
    if (submitting.value || !allowLegacyLogin.value) return;
    return signIn('legacy', auth.legacyLogin);
  }

  return { username, password, submitting, allowRegister, allowLegacyLogin, submit, legacyLogin };
}

export function useRegisterForm() {
  const auth = useAuthSession();
  const notify = useNotify();
  const policy = useRegistrationPolicy();
  const registration = policy.state('allow_register');
  const registrationClosed = computed(() => registration.value === 'closed');
  const studentNoRequired = computed(() => policy.value.value?.require_student_no === true);
  const username = ref('');
  const nickname = ref('');
  const email = ref('');
  const studentNo = ref('');
  const password = ref('');
  const confirmPassword = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  const success = ref(false);
  watch(
    registrationClosed,
    (closed) => {
      if (!closed && errorMessage.value === '当前暂不开放注册。') errorMessage.value = '';
    },
    { immediate: true },
  );
  watch(
    policy.failed,
    (failed) => {
      if (failed) notify.error('暂时无法读取注册设置。');
    },
    { immediate: true },
  );

  async function submit() {
    if (submitting.value || success.value || registration.value !== 'open') return;
    errorMessage.value = '';
    if (studentNoRequired.value && !studentNo.value.trim()) {
      errorMessage.value = '请输入学号。';
      notify.error(errorMessage.value);
      return;
    }
    if (password.value !== confirmPassword.value) {
      errorMessage.value = '两次输入的密码不一致。';
      notify.error(errorMessage.value);
      return;
    }
    submitting.value = true;
    try {
      await auth.register({
        username: username.value.trim(),
        password: password.value,
        ...(nickname.value.trim() ? { nickname: nickname.value.trim() } : {}),
        ...(email.value.trim() ? { email: email.value.trim() } : {}),
        ...(studentNo.value.trim() ? { student_no: studentNo.value.trim() } : {}),
      });
      password.value = '';
      confirmPassword.value = '';
      success.value = true;
      notify.success('注册成功。请使用新账户登录。');
    } catch (error) {
      if (isAuthHandled(error)) return;
      errorMessage.value = authErrorMessage(error, 'register');
      notify.error(errorMessage.value);
      if (error instanceof ApiError && error.status === 403 && error.code === 'PERM_FORBIDDEN') {
        password.value = '';
        confirmPassword.value = '';
        void policy.reject('allow_register');
      } else if (error instanceof ApiError && (error.status === 400 || error.status === 503)) {
        policy.retry();
      }
    } finally {
      submitting.value = false;
    }
  }

  return {
    username,
    nickname,
    email,
    studentNo,
    password,
    confirmPassword,
    submitting,
    errorMessage,
    success,
    registrationClosed,
    registrationOpen: computed(() => registration.value === 'open'),
    studentNoRequired,
    policyFailed: policy.failed,
    policyPending: policy.pending,
    retryPolicy: policy.retry,
    submit,
  };
}

export function usePasswordForm() {
  const auth = useAuthSession();
  const notify = useNotify();
  const route = useRoute();
  const router = useRouter();
  const newPassword = ref('');
  const confirmPassword = ref('');
  const submitting = ref(false);
  const newPasswordError = ref('');
  const confirmPasswordError = ref('');
  const restricted = computed(() => auth.state.status === 'first-password');
  watch(
    newPassword,
    () => {
      newPasswordError.value = '';
      confirmPasswordError.value = '';
    },
    { flush: 'sync' },
  );
  watch(confirmPassword, () => (confirmPasswordError.value = ''), { flush: 'sync' });

  async function cancelFirstChange() {
    if (submitting.value || !restricted.value) return;
    await auth.logout();
    const redirect = safeReturnPath(route.query.redirect);
    await router.replace({ name: 'Login', query: redirect ? { redirect } : undefined });
  }

  function validate() {
    const password = newPassword.value;
    const valid =
      password.length >= 8 &&
      password.length <= 64 &&
      !/[^!-~]/.test(password) &&
      /[a-z]/i.test(password) &&
      /[0-9]/.test(password);
    newPasswordError.value = valid
      ? ''
      : '密码须为 8–64 位可打印 ASCII 字符（不含空格），并包含字母和数字。';
    confirmPasswordError.value =
      password === confirmPassword.value ? '' : '两次输入的新密码不一致。';
    return !newPasswordError.value && !confirmPasswordError.value;
  }

  async function submit(event: SubmitEvent) {
    if (submitting.value) return;
    if (!validate()) {
      const form = event.currentTarget;
      const field = newPasswordError.value ? 'new_password' : 'confirm_password';
      await nextTick();
      if (form instanceof HTMLFormElement) {
        const input = form.elements.namedItem(field);
        if (input instanceof HTMLInputElement) input.focus();
      }
      return;
    }
    const wasRestricted = restricted.value;
    const redirect = safeReturnPath(route.query.redirect);
    submitting.value = true;
    try {
      if (!(await auth.firstPassword({ new_password: newPassword.value }))) return;
      newPassword.value = '';
      confirmPassword.value = '';
      if (wasRestricted) {
        await router.replace({ name: 'Login', query: { passwordChanged: '1' } });
      } else {
        notify.success('密码修改成功！');
        await router.replace(redirect ?? '/');
      }
    } catch (error) {
      if (isAuthHandled(error)) return;
      notify.error(authErrorMessage(error, 'password'));
      if (wasRestricted && error instanceof ApiError && error.status === 401) {
        auth.invalidateSession();
        await router.replace({ name: 'Login', query: redirect ? { redirect } : undefined });
      }
    } finally {
      submitting.value = false;
    }
  }

  return {
    newPassword,
    confirmPassword,
    newPasswordError,
    confirmPasswordError,
    submitting,
    restricted,
    cancelFirstChange,
    submit,
  };
}
