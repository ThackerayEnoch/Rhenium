import { useNotify } from '@/shared/notify';
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { ApiError } from '@/api/errors';
import { useRegistrationPolicy } from '@/features/policy/queries';
import { useAuthSession } from './injection';
import { authErrorMessage } from './messages';
import { safeReturnPath } from './session';

export function useLoginForm() {
  const auth = useAuthSession();
  const notify = useNotify();
  const route = useRoute();
  const router = useRouter();
  const username = ref('');
  const password = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  if (route.query.passwordChanged === '1') notify.success('密码已更新，请使用新密码登录。');

  async function submit() {
    if (submitting.value) return;
    errorMessage.value = '';
    if (!username.value.trim() || !password.value) {
      errorMessage.value = '请输入用户名和密码。';
      notify.error(errorMessage.value);
      return;
    }
    submitting.value = true;
    try {
      await auth.login({ username: username.value.trim(), password: password.value });
      password.value = '';
      if (auth.state.status === 'authenticated') notify.success('登录成功。');
      await router.replace(safeReturnPath(route.query.redirect) ?? '/');
    } catch (error) {
      errorMessage.value = authErrorMessage(error, 'login');
      notify.error(errorMessage.value);
    } finally {
      submitting.value = false;
    }
  }

  return { username, password, submitting, errorMessage, submit };
}

export function useRegisterForm() {
  const auth = useAuthSession();
  const notify = useNotify();
  const policy = useRegistrationPolicy();
  const registrationClosed = computed(() => policy.blocked('allow_register'));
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
      if (closed && !errorMessage.value) notify.warn('当前暂不开放注册。');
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
    if (submitting.value || success.value || registrationClosed.value) return;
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
  const currentPassword = ref('');
  const newPassword = ref('');
  const confirmPassword = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  const successMessage = ref('');
  const restricted = computed(() => auth.state.status === 'first-password');
  const firstChange = computed(
    () => restricted.value || auth.state.user?.password_initialized === false,
  );

  function loginAfterChange(changed: boolean) {
    const redirect = safeReturnPath(route.query.redirect);
    return router.replace({
      name: 'Login',
      query: {
        ...(changed ? { passwordChanged: '1' } : {}),
        ...(redirect && router.resolve(redirect).name !== 'ChangePassword' ? { redirect } : {}),
      },
    });
  }

  async function cancelFirstChange() {
    if (submitting.value) return;
    newPassword.value = '';
    confirmPassword.value = '';
    await auth.logout();
    await loginAfterChange(false);
  }

  async function retrySession() {
    await auth.initialize(true);
    if (auth.state.status === 'anonymous') await router.replace('/login');
  }

  async function submit() {
    if (submitting.value) return;
    errorMessage.value = '';
    successMessage.value = '';
    if (newPassword.value !== confirmPassword.value) {
      errorMessage.value = '两次输入的新密码不一致。';
      notify.error(errorMessage.value);
      return;
    }
    submitting.value = true;
    try {
      if (firstChange.value) {
        const wasRestricted = restricted.value;
        await auth.firstPassword({ new_password: newPassword.value });
        newPassword.value = '';
        confirmPassword.value = '';
        if (wasRestricted) await loginAfterChange(true);
        else {
          successMessage.value = '密码已设置。当前登录状态保持有效。';
          notify.success(successMessage.value);
        }
      } else {
        await auth.changePassword({
          old_password: currentPassword.value,
          new_password: newPassword.value,
        });
        currentPassword.value = '';
        newPassword.value = '';
        confirmPassword.value = '';
        await router.replace({ path: '/login', query: { passwordChanged: '1' } });
      }
    } catch (error) {
      errorMessage.value = authErrorMessage(error, 'password');
      notify.error(errorMessage.value);
      if (restricted.value && error instanceof ApiError && error.status === 401) {
        auth.invalidateSession();
        await loginAfterChange(false);
        return;
      }
    } finally {
      submitting.value = false;
    }
  }

  return {
    auth,
    currentPassword,
    newPassword,
    confirmPassword,
    submitting,
    errorMessage,
    successMessage,
    firstChange,
    restricted,
    cancelFirstChange,
    retrySession,
    submit,
  };
}
