import type { Page } from '@playwright/test';
import type { components } from '../../src/api/generated/schema';

type FeaturePolicy = components['schemas']['FeaturePolicy'];
type RegistrationPolicy = components['schemas']['RegistrationPolicy'];

function mockPolicyGet(
  page: Page,
  path: string,
  readPolicy: () => FeaturePolicy | RegistrationPolicy,
) {
  return page.route(`**${path}`, (route) => {
    if (route.request().method() !== 'GET') return route.continue();
    return route.fulfill({
      status: 200,
      json: { code: 'OK', message: 'fixture', trace_id: 'e2e', data: readPolicy() },
    });
  });
}

export function mockRegistrationPolicy(page: Page, registrationOpen = () => true) {
  return mockPolicyGet(page, '/api/auth/registration-policy', () => ({
    allow_register: registrationOpen(),
    require_student_no: false,
  }));
}

export function mockOpenFeaturePolicy(page: Page) {
  return mockPolicyGet(page, '/api/system/feature-policy', () => ({
    allow_avatar_upload: true,
    allow_profile_update: true,
    allow_submission: true,
    allow_issue_feedback: true,
  }));
}
