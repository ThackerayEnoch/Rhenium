import { computed, ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useAuthSession } from './injection';
import { authErrorMessage } from './messages';
import { safeReturnPath } from './session';

export function useLoginForm() {
  const auth = useAuthSession();
  const route = useRoute();
  const router = useRouter();
  const username = ref('');
  const password = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  const passwordChanged = route.query.passwordChanged === '1';

  async function submit() {
    if (submitting.value) return;
    errorMessage.value = '';
    if (!username.value.trim() || !password.value) {
      errorMessage.value = '请输入用户名和密码。';
      return;
    }
    submitting.value = true;
    try {
      await auth.login({ username: username.value.trim(), password: password.value });
      password.value = '';
      await router.replace(safeReturnPath(route.query.redirect) ?? '/');
    } catch (error) {
      errorMessage.value = authErrorMessage(error, 'login');
    } finally {
      submitting.value = false;
    }
  }

  return { username, password, submitting, errorMessage, passwordChanged, submit };
}

export function useRegisterForm() {
  const auth = useAuthSession();
  const username = ref('');
  const nickname = ref('');
  const email = ref('');
  const studentNo = ref('');
  const password = ref('');
  const confirmPassword = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  const success = ref(false);

  async function submit() {
    if (submitting.value || success.value) return;
    errorMessage.value = '';
    if (password.value !== confirmPassword.value) {
      errorMessage.value = '两次输入的密码不一致。';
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
    } catch (error) {
      errorMessage.value = authErrorMessage(error, 'register');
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
    submit,
  };
}

export function usePasswordForm() {
  const auth = useAuthSession();
  const router = useRouter();
  const currentPassword = ref('');
  const newPassword = ref('');
  const confirmPassword = ref('');
  const submitting = ref(false);
  const errorMessage = ref('');
  const successMessage = ref('');
  const firstChange = computed(() => auth.state.user?.password_initialized === false);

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
      return;
    }
    submitting.value = true;
    try {
      if (firstChange.value) {
        await auth.firstPassword({ new_password: newPassword.value });
        successMessage.value = '密码已设置。当前登录状态保持有效。';
        newPassword.value = '';
        confirmPassword.value = '';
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
    retrySession,
    submit,
  };
}
