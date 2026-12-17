// Home. It loads on first use.
import { lazy, Suspense } from "react";
import { Loading } from "./AssetTab";

const Welcome = lazy(() => import("./Welcome"));

export function Dashboard() {
  return (
    <Suspense fallback={<Loading />}>
      <Welcome />
    </Suspense>
  );
}
