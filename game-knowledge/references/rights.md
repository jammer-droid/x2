# 출처별 이용 조건

라이브러리는 원본 문서·코드·에셋의 권리를 개별 항목으로 관리한다. [카탈로그](catalog.json)의 `rights_profile`이 연결하는 근거 URL·확인일·허용 범위가 기준이다. 이 안내는 출처마다 혼동하기 쉬운 범위를 설명한다.

**분석 전용은 라이브러리가 선택한 보수적인 관리 정책이다.** 공개 열람은 확인했지만 원본 저장·수정·재배포·제작 입력의 허용 근거를 확보하지 못한 경우, 그 권한을 `unknown`으로 두고 직접 작성한 분석만 보존한다. 이 표시는 저자가 모든 사용을 명시적으로 금지했다는 뜻이 아니다. `unknown`을 `allowed`로 간주하지 않는다.

## 저장한 원본을 읽을 때

| 출처 | 보존 범위와 주의점 |
| --- | --- |
| [Game Mechanic Explorer](https://gamemechanicexplorer.com/) | 예제 코드는 MIT, 예제 아트는 별도 CC BY 범위다. 코드의 허용을 웹사이트·제3자 스크립트 전체에 확대하지 않는다. 코드만으로 실행에 필요한 에셋과 엔진까지 갖춰졌다는 뜻은 아니다. |
| [Game Programming Patterns](https://gameprogrammingpatterns.com/contents.html) | [저자 저장소 LICENSE](https://github.com/munificent/game-programming-patterns/blob/898b1f2e1818c80d7eed5eba98e9903ec13b7771/LICENSE)는 책의 HTML·Markdown·CSS 등과 나머지 파일의 라이선스를 구분한다. 책 원문은 CC BY-NC-ND 조건으로 그대로 보존하고 가공 분석과 분리한다. |
| [MDA](https://users.cs.northwestern.edu/~hunicke/MDA.pdf) | 저자 기관이 공개한 PDF를 개인 열람용으로 보존한다. 공개 재배포 라이선스까지 확보한 자료로 취급하지 않는다. |
| [Red Blob Games](https://www.redblobgames.com/) | A* 코드의 Apache-2.0, 육각 격자 코드의 CC0는 각 파일에 적용한다. 저자가 다운로드 링크로 제공한 Org 원문은 개인 학습용으로 보존하며 코드 권한을 글에 확대하지 않는다. |
| [Game AI Pro](https://www.gameaipro.com/) | 공식 페이지는 장별 무료 다운로드를 제공하면서 재배포·재인쇄·다른 사이트 호스팅을 금지한다. 로컬 PDF가 있어도 공유 저장소에 올리지 않는다. |
| [Game Accessibility Guidelines](https://gameaccessibilityguidelines.com/excel-checklist-download/) | 공식 다운로드 워크북을 보존한다. 워크북의 다운로드와 배포·상업적 재사용은 다른 권한이다. |
| [Godot 문서](https://raw.githubusercontent.com/godotengine/godot-docs/a272665d44635ec24da0d73835198b3273c58053/README.md) | 엔진의 클래스 XML에는 [MIT 고지](https://raw.githubusercontent.com/godotengine/godot/1d0a6fe97e8e19781f4915dafa6f745f795ce73e/LICENSE.txt)를 동봉한다. 튜토리얼 RST에는 Juan Linietsky, Ariel Manzur and the Godot community, 제목·출처, [CC BY 3.0](https://raw.githubusercontent.com/godotengine/godot-docs/a272665d44635ec24da0d73835198b3273c58053/LICENSE.txt)을 표시하고 수정 시 변경 내용을 밝힌다. 라이브러리는 두 고지와 문서를 제작 입력에서 제외하며, 원문 권한을 렌더링된 HTML의 테마·주변 파일에 확대하지 않는다. |
| [Normalcoco Unity 2D Combat Toolkit](https://raw.githubusercontent.com/Normalcoco/Unity-2D-Combat-Toolkit/9208e6e09573b8aaf42419f4765b16a1338eb337/README.md) | 라이브러리는 실험 버전 `0.1.0-preview.1`의 런타임·테스트 C# 소스만 제작 입력으로 허용한다. 사용자는 코드 사본이나 상당 부분을 포함할 때 [MIT 저작권·허가 고지](https://raw.githubusercontent.com/Normalcoco/Unity-2D-Combat-Toolkit/9208e6e09573b8aaf42419f4765b16a1338eb337/LICENSE)를 동봉한다. README와 고지는 확인용이다. 라이브러리는 이 자료를 설계 사례로 보존하며 Unity 실행·호환성과 테스트 결과를 검증하지 않았다. |
| [Saltmire](https://github.com/saltmire/saltmire-hitbox-lite) · [Kelvarion](https://github.com/Kelvarion/godot-hitbox-hurtbox) | 고정 커밋의 히트박스·허트박스 코드와 MIT LICENSE를 보존했다. 사용 시 저작권·허가 고지를 유지한다. 저장한 코드의 범위를 에셋이나 의존성에 확대하지 않으며 실행 검증 완료를 뜻하지 않는다. |

원본은 Git에서 제외하고 별도 로컬 백업으로 보관한다. 저장된 HTML은 정적 원문이며 외부 그림·스타일·스크립트를 모두 내려받은 사이트 복제본은 아니다. 상호작용 시연과 영상은 실행·재생 검증을 했다고 간주하지 않는다. Game Programming Patterns는 상대 경로의 그림·CSS를 함께 보존하지만 사이트 루트 링크와 웹 전용 기능은 남아 있다. 로컬 목차와 뒤로 가기를 사용한다.

PDF 텍스트 추출은 글꼴과 인코딩 때문에 불완전할 수 있다. 검색 결과가 없다는 이유로 본문에 내용이 없다고 확정하지 말고 필요한 페이지를 직접 확인한다.

## 글의 분석과 코드의 사용을 구분하기

| 제공자·자료 | 라이브러리의 구분 |
| --- | --- |
| Cobo Makes Games | 개발 글은 Mytheria 사례 분석으로 관리한다. 별도 공개 저장소의 MIT 코드가 있으면 저장소의 LICENSE와 적용 파일을 확인한다. 코드 공개가 블로그 글의 복제 허용을 대신하지 않는다. |
| Phaser | 웹 튜토리얼은 분석만 보존한다. 예제 저장소 README는 코드를 MIT로, package.json은 ISC로 표시한다. 이 충돌을 해소하지 못해 보관 예제는 개인 학습용으로 두고 제작 입력·상업 이용·수정·재배포 권한은 미확인으로 기록했다. 에셋은 별도 범위다. |
| Godot·BehaviorTree.CPP 등 도구 | 소프트웨어와 문서가 같은 라이선스라고 가정하지 않는다. 코드 원본의 포함 여부와 권한은 개별 카탈로그 항목에서 확인한다. |
| Unity·Epic Games·Aseprite | 무료 공개 문서를 한국어로 분석한다. 엔진이나 도구의 소스 라이선스를 문서 전체에 확대하지 않는다. 버전과 설정 전제는 각 분석 문서에 남긴다. |
| Microsoft Xbox Accessibility Guidelines | 공개 가이드라인을 분석하며 지침 본문의 재배포 권한을 별도로 추정하지 않는다. |
| Rivals 2 Workshop·PlayStation Blog | 게임별 데이터 구조와 개발 사례를 분석한다. 게임 자체의 코드·모델·모션·캡처를 사용할 권한까지 뜻하지 않는다. |
| Game Developer·80 Level·Aztez·GDKeys·CritPoints·Hylu·IVXN·Quod 등 | 공개 글에서 확인한 원리와 사례를 분석한다. 작성자별 명시적 허용이 없는 원문 전체·이미지·시연은 일괄 수집하지 않는다. |
| Steve Swink·Maddy Thorson·DaveTech·Gaffer on Games | 원문 사실과 적용 가설을 나누어 학습 문서를 작성한다. 해당 글의 저작권과 별도 공개 코드의 권리는 독립적으로 판단한다. |
| Effekseer | 엔진의 MIT를 문서·텍스처·시연에 일괄 적용하지 않는다. 타격 효과 튜토리얼은 원리 분석으로 관리한다. |

[출처별 분석 목차](../knowledge/references/README.md)에서 저자·제목과 원문 위치를 찾을 수 있다. 분석의 검증 시나리오는 재현해야 할 조건이며 실제 게임 실행 결과를 대신하지 않는다.

## 에셋과 시각 레퍼런스

[개별 에셋 카탈로그](assets.md)는 무료 항목의 용도와 출처를 제공한다. 대용량 에셋 파일은 내려받지 않았다.

- Kenney·Quaternius·Poly Haven·ambientCG는 확인된 개별 무료 에셋의 라이선스를 사용한다. 유료 번들·후원자 전용 항목·무료판에 없는 구성은 포함한다고 가정하지 않는다. Quaternius Universal Animation Library의 무료판은 전체 팩과 구분한다.
- OpenGameArt는 작품별 라이선스와 출처 표시 조건을 확인한다. 사이트 전체를 CC0로 분류하지 않는다.
- Poly Haven의 CC0 에셋은 웹사이트 본문·미리보기와 권리가 다르며 [웹사이트 이용 조건](https://polyhaven.com/license)과 [API 조건](https://github.com/Poly-Haven/Public-API/blob/master/ToS.md)을 별도로 적용한다.
- Lospec은 API 제공 자체가 모든 팔레트·튜토리얼의 재사용 허가를 뜻하지 않는다. 개별 작가의 권리와 [서비스 조건](https://lospec.com/terms-and-conditions)을 확인한다.
- Mixamo는 [공식 FAQ](https://helpx.adobe.com/creative-cloud/faq/mixamo-faq.html)의 이용 조건을 적용한다. 무료 사용과 원본 재판매·재배포, CC0는 같은 뜻이 아니다.
- Game UI Database와 Interface In Game의 상용 게임 화면은 분석 대상이다. 캡처를 직접 제작 에셋으로 사용할 허용 근거는 확보하지 않았다.
- [Real Time VFX](https://realtimevfx.com/t/terms-of-service/4)와 [Game Anim](https://www.gameanim.com/terms-of-use/)은 게시물 권리와 자동 접근·복제 조건을 확인한다. 공개 열람만으로 대량 수집을 허용한다고 판단하지 않는다.
