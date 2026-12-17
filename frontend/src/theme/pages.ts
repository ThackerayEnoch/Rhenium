import type { ComponentType } from 'react';
import type { CatalogModel } from '@/features/preview/catalog';

export interface PageModels {
  Home: { notices: readonly { title: string; date: string; content: string }[] };
  Login: {
    username: string;
    setUsername: (name: string) => void;
    password: string;
    setPassword: (value: string) => void;
  };
  Problems: CatalogModel;
  AdminProblems: CatalogModel;
  Forbidden: undefined;
  NotFound: undefined;
}
export type PageId = keyof PageModels;
export type View<K extends PageId> = ComponentType<{ model: PageModels[K] }>;
export type Theme = {
  id: string;
  name: string;
  pages: { [K in PageId]: () => Promise<{ default: View<K> }> };
};
